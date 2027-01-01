//! What the content pane shows, and the Back / Forward history. Each history entry keeps its
//! own songs, title and search words, so going back shows the page exactly as it was left.
use crate::model::{HomeShelf, Keep, Kind, Page, Track};

/// Entries kept in each direction, so a long session doesn't hold every list it opened.
const DEPTH: usize = 40;

#[derive(Clone, Default, Debug)]
pub struct View {
    /// Which page draws this: "home", "search", "library", "spotify", "collection", "history", "downloads", "settings".
    pub page: String,
    /// The collection's name.
    pub title: String,
    /// What is known about it: "Daft Punk · 2013", "126 songs · 8 hours".
    pub subtitle: String,
    /// The words that were searched for, and what was looked for.
    pub query: String,
    pub kind: Kind,
    /// Songs first, then albums, playlists and artists (ids starting "browse:").
    pub tracks: Vec<Track>,
    /// The album or playlist this shows, for its cover.
    pub focus: Option<Track>,
    /// Further rows on artist and album pages.
    pub shelves: Vec<HomeShelf>,
    /// Asks for the next part of the list. A search fetches it as its end comes into view;
    /// an album or playlist is still arriving while this is set.
    pub more: Option<String>,
    pub loading_more: bool,
    /// An artist's full song list, to open.
    pub all_songs: Option<String>,
    /// One of the account's own playlists.
    pub own: bool,
    /// Follows the artist, or saves the album or playlist.
    pub keep: Option<Keep>,
    /// Its songs are still being fetched.
    pub loading: bool,
    /// Where a search looks, and what has come back so far.
    pub search: crate::find::Search,
    /// Set by `Nav` when the view is opened.
    pub id: u64,
}

impl View {
    pub fn page(page: &str) -> Self { Self { page: page.into(), ..Default::default() } }
    /// Puts songs before collections, keeping the order within each.
    pub fn set_tracks(&mut self, mut tracks: Vec<Track>) {
        tracks.sort_by_key(Track::is_collection);
        self.tracks = tracks;
    }
    /// Fills the view from what was fetched for it.
    pub fn fill(&mut self, page: Page) {
        if self.title.is_empty() { self.title = page.title; }
        self.subtitle = page.subtitle;
        if self.focus.is_none() && !page.id.is_empty() { self.focus = Some(Track { id: format!("browse:{}", page.id), title: self.title.clone(), ..Default::default() }); }
        if let Some(focus) = self.focus.as_mut().filter(|f| f.image.is_empty()) { focus.image = page.image; }
        self.shelves = page.shelves;
        self.more = page.more;
        self.all_songs = page.all_songs;
        self.own = page.own;
        self.keep = page.keep;
        self.set_tracks(page.tracks);
    }
    /// Adds the next part of the list, leaving out what is already there.
    pub fn append(&mut self, page: Page) {
        let known: std::collections::HashSet<_> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let mut tracks = std::mem::take(&mut self.tracks);
        tracks.extend(page.tracks.into_iter().filter(|t| !known.contains(&t.id)));
        self.set_tracks(tracks);
        self.more = page.more;
        self.loading_more = false;
    }
    fn split(&self) -> usize { self.tracks.partition_point(|t| !t.is_collection()) }
    pub fn songs(&self) -> &[Track] { &self.tracks[..self.split()] }
    pub fn collections(&self) -> &[Track] { &self.tracks[self.split()..] }
}

pub struct Nav {
    pub view: View,
    back: Vec<View>,
    forward: Vec<View>,
    last_id: u64,
}

impl Default for Nav {
    fn default() -> Self { Self { view: View::page("home"), back: Vec::new(), forward: Vec::new(), last_id: 0 } }
}

impl Nav {
    /// Shows `view`, keeping the current one for Back. Returns the id its results arrive under.
    pub fn open(&mut self, mut view: View) -> u64 {
        self.last_id += 1;
        view.id = self.last_id;
        self.forward.clear();
        self.back.push(std::mem::replace(&mut self.view, view));
        if self.back.len() > DEPTH { self.back.remove(0); }
        self.last_id
    }
    /// Like `open`, but in place of the current view: a new search replaces the empty search page.
    pub fn replace(&mut self, mut view: View) -> u64 {
        self.last_id += 1;
        view.id = self.last_id;
        self.view = view;
        self.last_id
    }
    /// Drops what `keep` turns down from every page, those behind and ahead as well.
    pub fn retain(&mut self, keep: impl Fn(&Track) -> bool) {
        for view in self.back.iter_mut().chain(&mut self.forward).chain([&mut self.view]) {
            view.tracks.retain(&keep);
            for shelf in &mut view.shelves { shelf.tracks.retain(&keep); }
        }
    }
    /// Lets `change` change every song, on pages behind and ahead as well.
    pub fn each(&mut self, change: impl Fn(&mut Track)) {
        for view in self.back.iter_mut().chain(&mut self.forward).chain([&mut self.view]) {
            view.tracks.iter_mut().for_each(&change);
            for shelf in &mut view.shelves { shelf.tracks.iter_mut().for_each(&change); }
        }
    }
    pub fn can_back(&self) -> bool { !self.back.is_empty() }
    pub fn can_forward(&self) -> bool { !self.forward.is_empty() }
    pub fn back(&mut self) -> bool {
        let Some(view) = self.back.pop() else { return false };
        self.forward.push(std::mem::replace(&mut self.view, view));
        true
    }
    pub fn forward(&mut self) -> bool {
        let Some(view) = self.forward.pop() else { return false };
        self.back.push(std::mem::replace(&mut self.view, view));
        true
    }
    /// The view that asked for the results with this id, wherever it is in the history.
    /// `None` once it is gone, so late answers never land on another page.
    pub fn find(&mut self, id: u64) -> Option<&mut View> {
        std::iter::once(&mut self.view).chain(&mut self.back).chain(&mut self.forward).find(|v| v.id == id)
    }
    /// Forgets everything, for an account change.
    pub fn reset(&mut self) {
        let last_id = self.last_id;
        *self = Self { last_id, ..Default::default() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn t(id: &str) -> Track { Track { id: id.into(), ..Default::default() } }
    #[test]
    fn back_restores_each_pages_own_songs() {
        let mut nav = Nav::default();
        let search = nav.open(View { query: "golden".into(), loading: true, ..View::page("search") });
        nav.find(search).unwrap().set_tracks(vec![t("a"), t("b")]);
        let album = nav.open(View { title: "Album".into(), ..View::page("collection") });
        nav.find(album).unwrap().set_tracks(vec![t("c")]);
        let nested = nav.open(View { title: "Other".into(), ..View::page("collection") });
        nav.find(nested).unwrap().set_tracks(vec![t("d")]);
        assert!(nav.back());
        assert_eq!((nav.view.title.as_str(), nav.view.tracks[0].id.as_str()), ("Album", "c"));
        assert!(nav.back());
        assert_eq!((nav.view.query.as_str(), nav.view.tracks.len()), ("golden", 2));
        assert!(nav.forward());
        assert_eq!(nav.view.title, "Album");
        nav.back();
        nav.back();
        assert_eq!(nav.view.page, "home");
        assert!(!nav.back());
    }
    #[test]
    fn late_results_go_to_the_view_that_asked() {
        let mut nav = Nav::default();
        let slow = nav.open(View::page("search"));
        let fast = nav.replace(View::page("search"));
        assert!(nav.find(slow).is_none(), "a replaced search must not show its results");
        let album = nav.open(View::page("collection"));
        nav.find(fast).unwrap().set_tracks(vec![t("late")]);
        assert!(nav.view.tracks.is_empty() && nav.view.id == album);
        nav.back();
        assert_eq!(nav.view.tracks[0].id, "late");
    }
    #[test]
    fn longer_lists_arrive_in_parts() {
        let mut v = View { focus: Some(t("browse:VLPL1")), ..View::page("collection") };
        v.fill(Page { title: "Mix".into(), image: "cover".into(), tracks: vec![t("a"), t("b")], more: Some("2".into()), ..Default::default() });
        assert_eq!((v.title.as_str(), v.focus.as_ref().unwrap().image.as_str(), v.more.is_some()), ("Mix", "cover", true));
        v.append(Page { tracks: vec![t("b"), t("c")], ..Default::default() });
        assert_eq!((v.songs().len(), v.more.is_some()), (3, false));
    }
    #[test]
    fn songs_come_before_collections() {
        let mut v = View::default();
        v.set_tracks(vec![t("browse:MPRE1"), t("a"), t("browse:VL2"), t("b")]);
        assert_eq!(v.songs().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(v.collections().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["browse:MPRE1", "browse:VL2"]);
    }
}
