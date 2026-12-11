//! Visible YouTube IFrame player hosted by Windows WebView2, controlled from Rust.
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Mutex, OnceLock,
};
static ACTIVE: AtomicBool = AtomicBool::new(false);
static NATIVE_PREFERRED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
pub fn prefer_native(id: &str) -> bool {
    NATIVE_PREFERRED
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .contains(id)
}
pub fn remember_native(id: &str) {
    NATIVE_PREFERRED
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .insert(id.into());
}
static COMMANDS: OnceLock<Mutex<mpsc::Sender<Value>>> = OnceLock::new();
pub fn available() -> bool {
    COMMANDS.get().is_some()
}
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}
fn send(v: Value) {
    if let Some(tx) = COMMANDS.get() {
        let _ = tx.lock().unwrap().send(v);
    }
}
pub fn load(id: &str) {
    ACTIVE.store(true, Ordering::Relaxed);
    send(json!({"kind":"load","id":id}));
}
pub fn leave() {
    send(json!({"kind":"stop"}));
    ACTIVE.store(false, Ordering::Relaxed);
}
pub fn control(kind: &str, value: f64) {
    send(json!({"kind":kind,"value":value}));
}
pub struct Player {
    view: wry::WebView,
    _context: wry::WebContext,
    rx: mpsc::Receiver<Value>,
    last: Option<[f64; 4]>,
    loading: Option<std::time::Instant>,
}
impl Player {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Result<Self, String> {
        let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
        let address = server
            .server_addr()
            .to_ip()
            .ok_or("No local player address")?;
        let path = format!("/player-{:016x}", rand::random::<u64>());
        let origin = format!("http://{address}");
        let page = format!("{origin}{path}");
        let html = include_str!("embedded.html").replace("__ORIGIN__", &origin);
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let response = if request.method() == &tiny_http::Method::Get
                    && request.url() == path
                {
                    tiny_http::Response::from_string(html.clone()).with_header(
                        tiny_http::Header::from_bytes("Content-Type", "text/html; charset=utf-8")
                            .unwrap(),
                    )
                } else {
                    tiny_http::Response::from_string("Not found").with_status_code(404)
                };
                let _ = request.respond(response);
            }
        });
        let (tx, rx) = mpsc::channel();
        let ctx = cc.egui_ctx.clone();
        let allowed = page.clone();
        // Keep WebView2's profile in the user's app data, not next to NIGTUBE.exe.
        let dir = dirs::data_local_dir().unwrap_or_default().join("NIGTUBE-Rust").join("Player");
        let _ = std::fs::create_dir_all(&dir);
        let mut context = wry::WebContext::new(Some(dir));
        let view = wry::WebViewBuilder::new_with_web_context(&mut context)
            .with_initialization_script_for_main_only(
                "window.__commands=[];window.command=c=>window.__commands.push(c);",
                true,
            )
            .with_url(&page)
            .with_visible(false)
            .with_autoplay(true)
            .with_background_color((0, 0, 0, 255))
            .with_ipc_handler(move |request| {
                if request.uri().to_string() != allowed {
                    return;
                }
                if let Ok(value) = serde_json::from_str::<Value>(request.body()) {
                    crate::native::embedded_event(value);
                    ctx.request_repaint();
                }
            })
            .build_as_child(cc)
            .map_err(|e| e.to_string())?;
        COMMANDS
            .set(Mutex::new(tx))
            .map_err(|_| "Player already initialized")?;
        if std::env::args().any(|a| a == "--online-check") {
            crate::native::play(
                crate::model::Track {
                    id: {
                        let args: Vec<_> = std::env::args().collect();
                        args.iter()
                            .position(|a| a == "--online-id")
                            .and_then(|i| args.get(i + 1))
                            .cloned()
                            .unwrap_or_else(|| "M7lc1UVf-VE".into())
                    },
                    title: "Embedded player check".into(),
                    artist: "YouTube Developers".into(),
                    image: String::new(),
                },
                None,
            );
            control("mute", 0.);
        }
        Ok(Self {
            view,
            _context: context,
            rx,
            last: None,
            loading: None,
        })
    }
    /// Positions the player over `bounds` (egui points). `parked` keeps it playing but moves it
    /// out of view while an egui overlay covers those bounds.
    pub fn frame(&mut self, bounds: Option<eframe::egui::Rect>, parked: bool, pixels_per_point: f32) {
        while let Ok(command) = self.rx.try_recv() {
            if command["kind"] == "load" {
                self.loading = Some(std::time::Instant::now());
            }
            if command["kind"] == "stop" {
                self.loading = None;
            }
            let _ = self
                .view
                .evaluate_script(&format!("window.command&&window.command({command})"));
        }
        if let Some(started) = self.loading {
            let snapshot = crate::native::snapshot();
            if snapshot.playing || !active() {
                self.loading = None;
            } else if snapshot.preparing && started.elapsed() > std::time::Duration::from_secs(12) {
                self.loading = None;
                if let Some(track) = snapshot.current {
                    crate::native::embedded_event(json!({"id":track.id,"error":5}));
                }
            }
        }
        if !active() {
            let args: Vec<_> = std::env::args().collect();
            if let Some(path) = args
                .iter()
                .position(|a| a == "--online-check")
                .and_then(|i| args.get(i + 1))
            {
                let snapshot = crate::native::snapshot();
                if snapshot.playing
                    && snapshot.position > 0.25
                    && snapshot
                        .current
                        .as_ref()
                        .is_some_and(|t| t.title == "Embedded player check")
                {
                    let _=std::fs::write(path,json!({"complete":true,"route":"native-fallback","position":snapshot.position}).to_string());
                    crate::native::stop();
                }
            }
        }
        let _ = self.view.set_visible(active() && bounds.is_some());
        // A native child window must use physical pixels to track egui's
        // bounds at both Windows DPI scaling and user-selected UI zoom.
        if let Some(bounds) = bounds.filter(|_| active()) {
            let mut r = [
                (bounds.left() * pixels_per_point) as f64,
                (bounds.top() * pixels_per_point) as f64,
                (bounds.width() * pixels_per_point) as f64,
                (bounds.height() * pixels_per_point) as f64,
            ];
            if parked {
                // Child windows paint above all egui content, so while a menu or dialog overlaps
                // the player it moves outside the parent's client area (clipped away) instead of
                // being hidden: size and visibility stay the same, so the page is not throttled
                // and playback continues uninterrupted.
                r[0] = -(r[2] + 64.);
                r[1] = -(r[3] + 64.);
            }
            if self.last != Some(r) {
                let _ = self.view.set_bounds(wry::Rect {
                    position: wry::dpi::PhysicalPosition::new(
                        r[0].round() as i32,
                        r[1].round() as i32,
                    )
                    .into(),
                    size: wry::dpi::PhysicalSize::new(r[2].round() as u32, r[3].round() as u32)
                        .into(),
                });
                self.last = Some(r);
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn test_commands() -> mpsc::Receiver<Value> {
    let (tx,rx)=mpsc::channel();
    assert!(COMMANDS.set(Mutex::new(tx)).is_ok());
    rx
}
