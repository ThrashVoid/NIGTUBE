//! In-app Google sign-in for YouTube Music, hosted by WebView2.
//!
//! The user signs in on Google's own pages inside a SkewPlay window; SkewPlay never
//! sees the password. Once music.youtube.com is reached with a signed-in session,
//! the session cookies are read from this window's own WebView2 profile (never
//! from the user's browser), validated against YouTube Music, and kept in Windows
//! Credential Manager exactly like the manual "Advanced" connection.
#[cfg(windows)]
use crate::hold::Hold;
use std::path::PathBuf;
#[cfg(windows)]
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[cfg(windows)]
const START: &str = "https://accounts.google.com/ServiceLogin?service=youtube&hl=en&continue=https%3A%2F%2Fmusic.youtube.com%2F";
#[cfg(windows)]
const MUSIC: &str = "https://music.youtube.com/";

#[cfg(windows)]
fn profile_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_default().join("NIGTUBE-Rust").join("SignIn")
}
fn signed_out_marker() -> PathBuf {
    dirs::data_local_dir().unwrap_or_default().join("NIGTUBE-Rust").join("signed-out")
}
/// After Disconnect, the next sign-in starts from a clean Google session so
/// another account can be chosen.
pub fn forget() {
    let path = signed_out_marker();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, b"1");
}

#[cfg(windows)]
pub struct SignIn {
    view: wry::WebView,
    _context: wry::WebContext,
    url: Arc<Mutex<String>>,
    checked: Instant,
    last: Option<[i32; 4]>,
    submitted: bool,
}

#[cfg(windows)]
impl SignIn {
    pub fn new(window: &impl raw_window_handle::HasWindowHandle, fresh: bool) -> Result<Self, String> {
        let dir = profile_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut context = wry::WebContext::new(Some(dir));
        let url = Arc::new(Mutex::new(String::new()));
        let seen = url.clone();
        let view = wry::WebViewBuilder::new_with_web_context(&mut context)
            .with_url(START)
            .with_visible(false)
            .with_focused(true)
            .with_background_color((18, 18, 18, 255))
            // Only real web pages: no file:, javascript: or custom schemes.
            .with_navigation_handler(|url| url.starts_with("https://") || url == "about:blank")
            // Google opens help pages in new windows; keep the user on the sign-in flow.
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_on_page_load_handler(move |_, url| *seen.hold() = url)
            .build_as_child(window)
            .map_err(|e| format!("The sign-in window could not open ({e}). Make sure Microsoft Edge WebView2 Runtime is installed."))?;
        let marker = signed_out_marker();
        if fresh || marker.exists() {
            let _ = view.clear_all_browsing_data();
            let _ = std::fs::remove_file(marker);
            let _ = view.load_url(START);
        }
        Ok(Self { view, _context: context, url, checked: Instant::now(), last: None, submitted: false })
    }

    /// Places the page over `bounds` (egui points). Returns the session headers
    /// once Google has signed the user in to YouTube Music.
    pub fn frame(&mut self, bounds: eframe::egui::Rect, pixels_per_point: f32) -> Option<String> {
        let r = [
            (bounds.left() * pixels_per_point).round() as i32,
            (bounds.top() * pixels_per_point).round() as i32,
            (bounds.width() * pixels_per_point).round().max(1.) as i32,
            (bounds.height() * pixels_per_point).round().max(1.) as i32,
        ];
        if self.last != Some(r) {
            let _ = self.view.set_bounds(wry::Rect {
                position: wry::dpi::PhysicalPosition::new(r[0], r[1]).into(),
                size: wry::dpi::PhysicalSize::new(r[2] as u32, r[3] as u32).into(),
            });
            if self.last.is_none() {
                let _ = self.view.set_visible(true);
                let _ = self.view.focus();
            }
            self.last = Some(r);
        }
        if self.submitted || self.checked.elapsed() < Duration::from_millis(600) {
            return None;
        }
        self.checked = Instant::now();
        let url = self.url.hold().clone();
        let Ok(page) = url::Url::parse(&url) else { return None };
        if page.host_str() != Some("music.youtube.com") {
            return None;
        }
        let cookies = self.view.cookies_for_url(MUSIC).ok()?;
        let header = session_cookie(cookies.iter().map(|c| (c.name(), c.value())))?;
        let auth_user = page
            .query_pairs()
            .find(|(k, _)| k == "authuser")
            .map(|(_, v)| v.into_owned())
            .filter(|v| v.len() <= 3 && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or_else(|| "0".into());
        self.submitted = true;
        let _ = self.view.set_visible(false);
        Some(format!("cookie: {header}\nx-goog-authuser: {auth_user}"))
    }

    pub fn finishing(&self) -> bool {
        self.submitted
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Builds a Cookie header from a signed-in YouTube session, or None while the
/// session has no account identity yet.
fn session_cookie<'a>(cookies: impl Iterator<Item = (&'a str, &'a str)>) -> Option<String> {
    let mut signed_in = false;
    let mut parts = Vec::new();
    for (name, value) in cookies {
        if name.is_empty() || !name.is_ascii() || !value.is_ascii() || name.contains([';', '=', '\r', '\n']) || value.contains([';', '\r', '\n']) {
            continue;
        }
        if (name == "SAPISID" || name == "__Secure-3PAPISID") && !value.is_empty() {
            signed_in = true;
        }
        parts.push(format!("{name}={value}"));
    }
    signed_in.then(|| parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::session_cookie;
    #[test]
    fn waits_for_an_account_and_drops_unsafe_values() {
        assert_eq!(session_cookie([("VISITOR_INFO1_LIVE", "abc")].into_iter()), None);
        let header = session_cookie([("SAPISID", "id/1"), ("bad", "x\ny"), ("PREF", "f6=40")].into_iter()).unwrap();
        assert_eq!(header, "SAPISID=id/1; PREF=f6=40");
    }
}
