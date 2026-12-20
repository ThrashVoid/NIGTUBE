//! Loads cover art over HTTP for egui's image widgets.
//!
//! egui_extras' loader starts one thread per image, never retries, and keeps a failure for
//! the rest of the session, so a Home page that asks for a hundred covers at once can leave
//! a few blank for good. This one fetches at most `WORKERS` covers at a time, retries a
//! failed fetch, and lets a cover that still failed be fetched again after `RETRY_AFTER`.
use eframe::egui::{
    load::{Bytes, BytesLoadResult, BytesLoader, BytesPoll, LoadError},
    mutex::Mutex,
};
use std::{
    collections::HashMap,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};

const WORKERS: usize = 6;
const ATTEMPTS: u32 = 3;
const RETRY_AFTER: Duration = Duration::from_secs(20);

#[derive(Clone)]
enum Entry {
    Pending,
    Ready(Arc<[u8]>, Option<String>),
    Failed(String, Instant),
}

type Cache = Arc<Mutex<HashMap<String, Entry>>>;

pub struct CoverLoader {
    cache: Cache,
    queue: Mutex<mpsc::Sender<(String, eframe::egui::Context)>>,
}

impl CoverLoader {
    pub const ID: &'static str = eframe::egui::generate_loader_id!(CoverLoader);

    pub fn new() -> Self {
        let cache: Cache = Default::default();
        let (tx, rx) = mpsc::channel::<(String, eframe::egui::Context)>();
        let rx = Arc::new(std::sync::Mutex::new(rx));
        for _ in 0..WORKERS {
            let rx = rx.clone();
            let cache = cache.clone();
            std::thread::spawn(move || loop {
                let job = rx.lock().unwrap().recv();
                let Ok((uri, ctx)) = job else { return };
                let entry = match fetch(&uri) {
                    Ok((bytes, mime)) => Entry::Ready(bytes, mime),
                    Err(error) => Entry::Failed(error, Instant::now()),
                };
                // Only fill an entry still waiting: `forget` may have dropped it meanwhile.
                let filled = match cache.lock().get_mut(&uri) {
                    Some(slot @ Entry::Pending) => { *slot = entry; true }
                    _ => false,
                };
                if filled { ctx.request_repaint(); }
            });
        }
        Self { cache, queue: Mutex::new(tx) }
    }
}

/// One cover, with up to `ATTEMPTS` tries on network errors, 429 and 5xx.
fn fetch(uri: &str) -> Result<(Arc<[u8]>, Option<String>), String> {
    let mut last = String::new();
    for attempt in 0..ATTEMPTS {
        if attempt > 0 { std::thread::sleep(Duration::from_millis(400 * 3u64.pow(attempt - 1))); }
        match ehttp::fetch_blocking(&ehttp::Request::get(uri)) {
            Ok(response) if response.ok => {
                let mime = response.content_type().map(str::to_owned);
                return Ok((response.bytes.into(), mime));
            }
            Ok(response) => {
                last = format!("{} {}", response.status, response.status_text);
                if response.status != 429 && response.status < 500 { break; }
            }
            Err(error) => last = error,
        }
    }
    Err(format!("Failed to load cover: {last}"))
}

impl BytesLoader for CoverLoader {
    fn id(&self) -> &str { Self::ID }

    fn load(&self, ctx: &eframe::egui::Context, uri: &str) -> BytesLoadResult {
        if !(uri.starts_with("https://") || uri.starts_with("http://")) {
            return Err(LoadError::NotSupported);
        }
        let mut cache = self.cache.lock();
        match cache.get(uri) {
            Some(Entry::Ready(bytes, mime)) => {
                return Ok(BytesPoll::Ready { size: None, bytes: Bytes::Shared(bytes.clone()), mime: mime.clone() });
            }
            Some(Entry::Pending) => return Ok(BytesPoll::Pending { size: None }),
            Some(Entry::Failed(error, at)) if at.elapsed() < RETRY_AFTER => {
                return Err(LoadError::Loading(error.clone()));
            }
            _ => {}
        }
        cache.insert(uri.to_owned(), Entry::Pending);
        drop(cache);
        let _ = self.queue.lock().send((uri.to_owned(), ctx.clone()));
        Ok(BytesPoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) { self.cache.lock().remove(uri); }

    fn forget_all(&self) { self.cache.lock().clear(); }

    fn byte_size(&self) -> usize {
        self.cache.lock().values().map(|e| match e { Entry::Ready(b, m) => b.len() + m.as_ref().map_or(0, |m| m.len()), _ => 0 }).sum()
    }

    fn has_pending(&self) -> bool {
        self.cache.lock().values().any(|e| matches!(e, Entry::Pending))
    }
}
