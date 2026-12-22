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
/// Downloaded cover files kept for quick re-display, oldest dropped first past this size.
const BYTES_BUDGET: usize = 24 * 1024 * 1024;

#[derive(Clone)]
enum Entry {
    Pending,
    Ready(Arc<[u8]>, Option<String>, Instant),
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
                    Ok((bytes, mime)) => Entry::Ready(bytes, mime, Instant::now()),
                    Err(error) => Entry::Failed(error, Instant::now()),
                };
                // Only fill an entry still waiting: `forget` may have dropped it meanwhile.
                let mut guard = cache.lock();
                let filled = match guard.get_mut(&uri) {
                    Some(slot @ Entry::Pending) => { *slot = entry; true }
                    _ => false,
                };
                if filled { trim(&mut guard); }
                drop(guard);
                if filled { ctx.request_repaint(); }
            });
        }
        Self { cache, queue: Mutex::new(tx) }
    }
}

/// Drops the least recently used cover files once they pass `BYTES_BUDGET`.
fn trim(cache: &mut HashMap<String, Entry>) {
    let mut total: usize = cache.values().map(|e| if let Entry::Ready(b, ..) = e { b.len() } else { 0 }).sum();
    if total <= BYTES_BUDGET { return; }
    let mut ready: Vec<(Instant, String, usize)> = cache.iter().filter_map(|(k, e)| if let Entry::Ready(b, _, at) = e { Some((*at, k.clone(), b.len())) } else { None }).collect();
    ready.sort_by_key(|r| r.0);
    for (_, key, len) in ready {
        if total <= BYTES_BUDGET * 3 / 4 { break; }
        cache.remove(&key);
        total -= len;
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
        match cache.get_mut(uri) {
            Some(Entry::Ready(bytes, mime, used)) => {
                *used = Instant::now();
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

    // The compressed file is small: keep it (within the budget) so a cover scrolled back into
    // view only needs decoding again, not downloading.
    fn forget(&self, uri: &str) { let mut cache = self.cache.lock(); if !matches!(cache.get(uri), Some(Entry::Ready(..))) { cache.remove(uri); } }

    fn forget_all(&self) { self.cache.lock().clear(); }

    fn byte_size(&self) -> usize {
        self.cache.lock().values().map(|e| match e { Entry::Ready(b, m, _) => b.len() + m.as_ref().map_or(0, |m| m.len()), _ => 0 }).sum()
    }

    fn has_pending(&self) -> bool {
        self.cache.lock().values().any(|e| matches!(e, Entry::Pending))
    }
}

/// Decodes covers off the UI thread, shrunk to at most `MAX_EDGE` pixels, and hands each
/// decoded picture to egui's texture cache once without keeping a copy: the texture is what
/// is drawn, so holding the pixels as well would double the memory every cover takes.
pub struct CoverImages {
    cache: Arc<Mutex<HashMap<String, Decoded>>>,
    queue: Mutex<mpsc::Sender<(String, Bytes, eframe::egui::Context)>>,
}

enum Decoded { Pending, Ready(Arc<eframe::egui::ColorImage>), Failed(String) }

const MAX_EDGE: u32 = 800;

impl CoverImages {
    pub const ID: &'static str = eframe::egui::generate_loader_id!(CoverImages);

    pub fn new() -> Self {
        let cache: Arc<Mutex<HashMap<String, Decoded>>> = Default::default();
        let (tx, rx) = mpsc::channel::<(String, Bytes, eframe::egui::Context)>();
        let rx = Arc::new(std::sync::Mutex::new(rx));
        for _ in 0..2 {
            let rx = rx.clone();
            let cache = cache.clone();
            std::thread::spawn(move || loop {
                let job = rx.lock().unwrap().recv();
                let Ok((uri, bytes, ctx)) = job else { return };
                let decoded = match decode(&bytes) { Ok(image) => Decoded::Ready(Arc::new(image)), Err(e) => Decoded::Failed(e) };
                let filled = match cache.lock().get_mut(&uri) {
                    Some(slot @ Decoded::Pending) => { *slot = decoded; true }
                    _ => false,
                };
                if filled { ctx.request_repaint(); }
            });
        }
        Self { cache, queue: Mutex::new(tx) }
    }
}

fn decode(bytes: &[u8]) -> Result<eframe::egui::ColorImage, String> {
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let image = if image.width().max(image.height()) > MAX_EDGE { image.resize(MAX_EDGE, MAX_EDGE, image::imageops::FilterType::Triangle) } else { image };
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(eframe::egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_flat_samples().as_slice()))
}

impl eframe::egui::load::ImageLoader for CoverImages {
    fn id(&self) -> &str { Self::ID }

    fn load(&self, ctx: &eframe::egui::Context, uri: &str, _hint: eframe::egui::SizeHint) -> eframe::egui::load::ImageLoadResult {
        use eframe::egui::load::ImagePoll;
        if !(uri.starts_with("https://") || uri.starts_with("http://")) { return Err(LoadError::NotSupported); }
        let mut cache = self.cache.lock();
        match cache.get(uri) {
            Some(Decoded::Ready(_)) => {
                let Some(Decoded::Ready(image)) = cache.remove(uri) else { unreachable!() };
                return Ok(ImagePoll::Ready { image });
            }
            Some(Decoded::Pending) => return Ok(ImagePoll::Pending { size: None }),
            Some(Decoded::Failed(e)) => return Err(LoadError::Loading(e.clone())),
            None => {}
        }
        drop(cache);
        match ctx.try_load_bytes(uri)? {
            BytesPoll::Ready { bytes, .. } => {
                self.cache.lock().insert(uri.to_owned(), Decoded::Pending);
                let _ = self.queue.lock().send((uri.to_owned(), bytes, ctx.clone()));
                Ok(ImagePoll::Pending { size: None })
            }
            BytesPoll::Pending { size } => Ok(ImagePoll::Pending { size }),
        }
    }

    fn forget(&self, uri: &str) { self.cache.lock().remove(uri); }

    fn forget_all(&self) { self.cache.lock().clear(); }

    fn byte_size(&self) -> usize {
        self.cache.lock().values().map(|d| if let Decoded::Ready(i) = d { i.pixels.len() * 4 } else { 0 }).sum()
    }

    fn has_pending(&self) -> bool { self.cache.lock().values().any(|d| matches!(d, Decoded::Pending)) }
}

/// Covers drawn recently. Textures of covers not drawn for a while are released (see
/// `release_unused`), so memory follows what is on screen, not everything ever browsed.
static SEEN: std::sync::Mutex<Option<HashMap<String, Instant>>> = std::sync::Mutex::new(None);

pub fn mark_used(uri: &str) {
    let mut seen = SEEN.lock().unwrap();
    let seen = seen.get_or_insert_with(HashMap::new);
    match seen.get_mut(uri) { Some(at) => *at = Instant::now(), None => { seen.insert(uri.to_owned(), Instant::now()); } }
}

/// Forgets the textures of covers not drawn in the last `idle`.
pub fn release_unused(ctx: &eframe::egui::Context, idle: Duration) {
    let stale: Vec<String> = {
        let mut seen = SEEN.lock().unwrap();
        let Some(seen) = seen.as_mut() else { return };
        let stale: Vec<String> = seen.iter().filter(|(_, at)| at.elapsed() > idle).map(|(k, _)| k.clone()).collect();
        for k in &stale { seen.remove(k); }
        stale
    };
    for uri in stale { ctx.forget_image(&uri); }
}

/// The colours and the smudged backdrop taken from one cover, decoded together off the UI thread.
pub struct Art { pub palette: crate::palette::Palette, pub smudge: Arc<crate::glass::Smudge> }

/// Takes the cover's file from the shared cover cache (downloading it only if no picture of it
/// has been shown yet) and hands its colours and backdrop to `done`. Returns whether it started;
/// otherwise the file is still on its way, so ask again on a later frame.
pub fn art(ctx: &eframe::egui::Context, id: &str, uri: &str, done: impl FnOnce(Option<Art>) + Send + 'static) -> bool {
    let Ok(BytesPoll::Ready { bytes, .. }) = ctx.try_load_bytes(uri) else { return false };
    let id = id.to_owned();
    std::thread::spawn(move || done(image::load_from_memory(&bytes).ok().map(|image| Art {
        palette: crate::palette::Palette::from_image(&image),
        smudge: Arc::new(crate::glass::Smudge::from_image(id, &image)),
    })));
    true
}
