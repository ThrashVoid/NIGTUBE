//! Opt-in phase timings for measuring load and playback latency.
//!
//! Set `SKEWPLAY_TRACE=1` before starting SkewPlay to print lines such as
//! `[skewplay-trace +1234.5ms] home.page1: 412.3ms` to stderr. Only phase names,
//! durations, routes and public video IDs are printed: never cookies, headers,
//! tokens or stream URLs. Release builds on Windows have no console; set
//! `SKEWPLAY_TRACE_FILE=C:\path\trace.txt` as well to append lines to a file.
//! Starting `SkewPlay.exe --trace` (the installer's "SkewPlay (timing log)"
//! shortcut) writes "SkewPlay trace.txt" to the Desktop instead.
use crate::hold::Hold;
use std::{
    collections::HashMap,
    fmt::Display,
    sync::{Mutex, OnceLock},
    time::Instant,
};

fn origin() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

/// Whether the program was started with this option.
pub fn flag(name: &str) -> bool {
    static ARGS: OnceLock<Vec<String>> = OnceLock::new();
    ARGS.get_or_init(|| if cfg!(target_arch = "wasm32") { Vec::new() } else { std::env::args().collect() }).iter().any(|a| a == name)
}

pub fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        origin();
        std::env::var("SKEWPLAY_TRACE").is_ok_and(|v| !v.is_empty() && v != "0")
            || std::env::var_os("SKEWPLAY_TRACE_FILE").is_some_and(|v| !v.is_empty())
            || flag_file().is_some()
    })
}

/// `--trace` on the command line: a trace file on the Desktop (or next to the
/// working directory when there is no Desktop).
fn flag_file() -> Option<std::path::PathBuf> {
    if cfg!(target_arch = "wasm32") || !std::env::args().any(|a| a == "--trace") {
        return None;
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from);
    let desktop = home.map(|h| h.join("Desktop")).filter(|d| d.is_dir());
    Some(desktop.unwrap_or_default().join("SkewPlay trace.txt"))
}

/// Print one trace line (no-op unless `SKEWPLAY_TRACE` is set).
pub fn log(phase: &str, detail: impl Display) {
    if enabled() {
        let line = format!("[skewplay-trace +{:.1}ms] {phase}: {detail}", origin().elapsed().as_secs_f64() * 1000.);
        eprintln!("{line}");
        if let Some(path) = std::env::var_os("SKEWPLAY_TRACE_FILE").map(std::path::PathBuf::from).or_else(flag_file) {
            use std::io::Write;
            static FILE: Mutex<()> = Mutex::new(());
            let _lock = FILE.lock();
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(file, "{line}");
            }
        }
    }
}

/// Measures a phase from creation until drop.
pub struct Span {
    phase: &'static str,
    detail: String,
    started: Instant,
}
pub fn span(phase: &'static str, detail: impl Display) -> Span {
    Span {
        phase,
        detail: if enabled() { detail.to_string() } else { String::new() },
        started: Instant::now(),
    }
}
impl Span {
    pub fn elapsed_ms(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.
    }
}
impl Drop for Span {
    fn drop(&mut self) {
        if enabled() {
            let extra = if self.detail.is_empty() { String::new() } else { format!(" ({})", self.detail) };
            log(self.phase, format_args!("{:.1}ms{extra}", self.elapsed_ms()));
        }
    }
}

fn clicks() -> &'static Mutex<HashMap<String, Instant>> {
    static CLICKS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    CLICKS.get_or_init(Default::default)
}
/// Record the moment a song was selected.
pub fn play_requested(id: &str) {
    if enabled() {
        let mut clicks = clicks().hold();
        if clicks.len() > 64 {
            clicks.clear();
        }
        clicks.insert(id.to_owned(), Instant::now());
        drop(clicks);
        log("play.requested", id);
    }
}
/// Report click-to-audio time once for the selected song.
pub fn play_audible(id: &str, route: &str) {
    if enabled() {
        if let Some(started) = clicks().hold().remove(id) {
            log("play.audible", format_args!("{:.1}ms via {route} ({id})", started.elapsed().as_secs_f64() * 1000.));
        }
    }
}
