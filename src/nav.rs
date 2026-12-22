//! What the content pane shows, and the Back / Forward history. Each history entry keeps its
//! own songs, title and search words, so going back shows the page exactly as it was left.
use crate::model::Track;

/// Entries kept in each direction, so a long session doesn't hold every list it opened.
const DEPTH: usize = 40;

#[derive(Clone, Default, Debug)]
pub struct View {
    /// Which page draws this: "home", "search", "library", "collection", "downloads", "settings".
    pub page: String,
    /// The collection's name.
    pub title: String,
    /// The words that were searched for.
    pub query: String,
    /// Songs first, then albums, playlists and artists (ids starting "browse:").
    pub tracks: Vec<Track>,
    /// The album or playlist this shows, for its cover.
    pub focus: Option<Track>,
    /// Its songs are still being fetched.
    pub loading: bool,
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
    fn songs_come_before_collections() {
        let mut v = View::default();
        v.set_tracks(vec![t("browse:MPRE1"), t("a"), t("browse:VL2"), t("b")]);
        assert_eq!(v.songs().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(v.collections().iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["browse:MPRE1", "browse:VL2"]);
    }
}
