use crate::model::Track;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum Repeat { #[default] Off, All, One }
impl Repeat { pub fn next(self)->Self { match self {Self::Off=>Self::All,Self::All=>Self::One,Self::One=>Self::Off} } pub fn label(self)->&'static str {match self{Self::Off=>"Repeat off",Self::All=>"Repeat queue",Self::One=>"Repeat song"}} }
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Queue { pub tracks: Vec<Track>, pub cursor: Option<usize>, pub shuffle: bool, pub repeat: Repeat, history: Vec<usize>, bag: Vec<usize>, #[serde(default)] play_next: bool, #[serde(default)] shuffle_started: bool,
 /// Identifies the list this queue came from, so picking another song from the same list
 /// moves within the queue (keeping songs added to it) instead of starting it again.
 #[serde(default)] source: u64,
 /// Songs the radio added, by id, and whether the queue was started as one.
 #[serde(default)] similar: std::collections::HashSet<String>, #[serde(default)] pub radio: bool }
fn fingerprint(tracks: &[Track]) -> u64 {
 use std::hash::{Hash, Hasher};
 let mut h = std::collections::hash_map::DefaultHasher::new();
 for t in tracks { t.id.hash(&mut h); }
 h.finish()
}
/// A random number below `n`.
fn random(n: usize) -> usize {
 #[cfg(feature = "desktop")] { rand::random::<u32>() as usize % n }
 #[cfg(not(feature = "desktop"))] { n - 1 }
}
impl Queue {
 /// Changes whenever the queue does, to know when to save it.
 pub fn fingerprint(&self) -> u64 { fingerprint(&self.tracks) ^ (self.cursor.map_or(0, |c| c as u64 + 1) << 3 | (self.shuffle as u64) << 2 | self.repeat as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) }
 pub fn current(&self) -> Option<&Track> { self.cursor.and_then(|i| self.tracks.get(i)) }
 /// Points the queue at `selected`, picked from `list`. The list becomes the queue, unless the
 /// queue already came from it. A song from outside the list (Recently played) is found in the
 /// queue, or becomes a queue of its own. Returns whether the queue was kept.
 pub fn play_from(&mut self, list: Vec<Track>, selected: &Track) -> bool {
  let listed = list.iter().any(|t| t.id == selected.id);
  let source = fingerprint(&list);
  if !listed || source == self.source {
   if let Some(i) = self.tracks.iter().position(|t| t.id == selected.id) { self.select(i); return true; }
  }
  self.seed(if listed { list } else { vec![selected.clone()] }, selected);
  self.source = if listed { source } else { 0 };
  false
 }
 /// Adds songs at the end, in play order: with shuffle on they join the songs still to come.
 pub fn extend(&mut self, tracks: impl IntoIterator<Item = Track>) {
  let mut ids: std::collections::HashSet<_> = self.tracks.iter().map(|t| t.id.clone()).collect();
  let from = self.tracks.len();
  self.tracks.extend(tracks.into_iter().filter(|t| !t.is_collection() && ids.insert(t.id.clone())));
  if self.shuffle && self.shuffle_started {
   for i in from..self.tracks.len() { let at = random(self.bag.len() + 1); self.bag.insert(at, i); }
  }
 }
 /// Songs of the radio join behind everything else, also when the rest is shuffled.
 pub fn go_on(&mut self, tracks: impl IntoIterator<Item = Track>) {
  let known: std::collections::HashSet<_> = self.tracks.iter().map(|t| t.id.clone()).collect();
  for t in tracks {
   if t.is_collection() || known.contains(&t.id) || !self.similar.insert(t.id.clone()) { continue; }
   if self.shuffle && self.shuffle_started { self.bag.insert(0, self.tracks.len()); }
   self.tracks.push(t);
  }
  self.trim();
 }
 pub fn is_similar(&self, track: &Track) -> bool { self.similar.contains(&track.id) }
 /// Takes the radio's songs that are still to come out again.
 pub fn drop_similar(&mut self) {
  let from = self.cursor.map_or(0, |c| c + 1);
  for i in (from..self.tracks.len()).rev() { if self.similar.contains(&self.tracks[i].id) { let t = self.tracks[i].id.clone(); self.remove(i); self.similar.remove(&t); } }
 }
 /// How many songs are still to come before the queue ends.
 pub fn left(&self) -> usize {
  let n = self.tracks.len();
  if self.shuffle { return if self.shuffle_started { self.bag.len() } else { n.saturating_sub(1) }; }
  n.saturating_sub(self.cursor.map_or(0, |c| c + 1))
 }
 /// A radio that plays all day doesn't keep everything it has played.
 fn trim(&mut self) {
  let Some(n) = self.cursor.and_then(|c| c.checked_sub(60)).filter(|n| *n > 0 && self.tracks.len() > 200 && !self.shuffle) else { return };
  for t in self.tracks.drain(..n) { self.similar.remove(&t.id); }
  self.cursor = self.cursor.map(|c| c - n);
  self.history.retain(|i| *i >= n);
  for i in &mut self.history { *i -= n; }
 }
 /// `list` has just grown by `added`: the queue grows too if it came from that list.
 pub fn grow(&mut self, list: &[Track], added: &[Track]) {
  if self.source == 0 || self.source != fingerprint(list) { return; }
  let all: Vec<_> = list.iter().chain(added).cloned().collect();
  self.extend(added.iter().cloned());
  self.source = fingerprint(&all);
 }
 pub fn seed(&mut self, tracks: Vec<Track>, selected: &Track) {
  let mut ids=std::collections::HashSet::new();
  self.tracks=tracks.into_iter().filter(|t|!t.id.starts_with("browse:")&&ids.insert(t.id.clone())).collect();
  if !self.tracks.iter().any(|t|t.id==selected.id){self.tracks.push(selected.clone());}
  self.source=0;self.radio=false;self.similar.clear();self.play_next=false;self.shuffle_started=false;self.cursor=self.tracks.iter().position(|t|t.id==selected.id);self.history.clear();self.bag.clear();
 }
 pub fn select(&mut self,index:usize)->Option<Track> { if index>=self.tracks.len(){return None;} if let Some(old)=self.cursor{if old!=index{self.history.push(old);}}self.cursor=Some(index);self.bag.retain(|i|*i!=index);Some(self.tracks[index].clone()) }
 pub fn advance(&mut self, backwards:bool, automatic:bool)->Option<Track>{
  let n=self.tracks.len(); if n==0{return None;}
  if automatic&&self.repeat==Repeat::One{return self.cursor.map(|i|self.tracks[i].clone());}
  if backwards {if let Some(i)=self.history.pop(){self.cursor=Some(i);return self.tracks.get(i).cloned();}return self.select(self.cursor.unwrap_or(0).saturating_sub(1));}
  if self.play_next{self.play_next=false;let at=self.cursor.map(|i|i+1).unwrap_or(0);if at<n{return self.select(at);}}
  if self.shuffle&&n>1 {
   if self.bag.is_empty(){if self.shuffle_started&&self.repeat==Repeat::Off{return None;}self.fill_bag();}
   let next=self.bag.pop()?;return self.select(next);
  }
  let next=self.cursor.map(|i|i+1).unwrap_or(0);
  if next<n{return self.select(next);}if self.repeat==Repeat::All{self.select(0)}else{None}
 }
 pub fn add(&mut self,track:Track,next:bool){let at=if next{self.cursor.map(|i|i+1).unwrap_or(0)}else{self.tracks.len()};self.tracks.insert(at,track);if next{self.play_next=true;}self.bag.clear();self.history.clear();self.shuffle_started=false;}
 pub fn remove(&mut self,index:usize){if index>=self.tracks.len(){return;}self.tracks.remove(index);self.play_next=false;self.shuffle_started=false;self.cursor=match self.cursor{Some(c) if c==index=>index.checked_sub(1),Some(c) if c>index=>Some(c-1),c=>c};self.bag.clear();self.history.clear();self.shuffle_started=false;}
 /// Drops the songs that `keep` turns down, except the current one.
 pub fn retain(&mut self,keep:impl Fn(&Track)->bool){for i in (0..self.tracks.len()).rev(){if Some(i)!=self.cursor&&!keep(&self.tracks[i]){self.remove(i);}}}
 pub fn reorder(&mut self,from:usize,to:usize){if from>=self.tracks.len()||to>=self.tracks.len()||from==to{return;}self.play_next=false;let cursor=self.cursor;let track=self.tracks.remove(from);self.tracks.insert(to,track);self.cursor=cursor.map(|c|if c==from{to}else if from<c&&c<=to{c-1}else if to<=c&&c<from{c+1}else{c});self.bag.clear();self.history.clear();self.shuffle_started=false;}
 fn fill_bag(&mut self){self.shuffle_started=true;self.bag=(0..self.tracks.len()).filter(|i|Some(*i)!=self.cursor).collect();for i in (1..self.bag.len()).rev(){let j=random(i+1);self.bag.swap(i,j);}}
 pub fn toggle_shuffle(&mut self){self.shuffle=!self.shuffle;self.bag.clear();self.history.clear();self.shuffle_started=false;}
 /// The current song and all that will follow it, in the order they will play.
 pub fn ahead(&mut self)->Vec<Track>{
  let Some(at)=self.cursor.filter(|i|*i<self.tracks.len()) else{return Vec::new();};
  let mut order=vec![at];
  if self.play_next&&at+1<self.tracks.len(){order.push(at+1);}
  if self.shuffle&&self.tracks.len()>1{
   if self.bag.is_empty()&&!(self.shuffle_started&&self.repeat==Repeat::Off){self.fill_bag();}
   order.extend(self.bag.iter().rev().filter(|i|!(self.play_next&&**i==at+1)));
  }else{
   order=(at..self.tracks.len()).collect();
   if self.repeat==Repeat::All{order.extend(0..at);}
  }
  order.into_iter().filter_map(|i|self.tracks.get(i).cloned()).collect()
 }
 /// Follows a player that keeps its own time to the song it plays now. One the queue doesn't
 /// know was picked elsewhere, or added to go on with, and joins it.
 pub fn follow(&mut self,track:&Track){
  if self.current().is_some_and(|t|t.id==track.id){return;}
  if self.ahead().get(1).is_some_and(|t|t.id==track.id){
   let one=self.repeat;if one==Repeat::One{self.repeat=Repeat::Off;}
   self.advance(false,true);self.repeat=one;
   if self.current().is_some_and(|t|t.id==track.id){return;}
  }
  if let Some(i)=self.tracks.iter().position(|t|t.id==track.id){self.select(i);return;}
  let at=self.cursor.map_or(0,|i|i+1).min(self.tracks.len());
  self.tracks.insert(at,track.clone());
  let up=|i:usize|if i>=at{i+1}else{i};
  self.bag=self.bag.iter().map(|i|up(*i)).collect();self.history=self.history.iter().map(|i|up(*i)).collect();
  self.select(at);
 }
 pub fn upcoming(&mut self)->Vec<Track>{
  if self.repeat==Repeat::One{return self.cursor.and_then(|i|self.tracks.get(i)).cloned().into_iter().collect();}
  if self.play_next{return self.tracks.iter().skip(self.cursor.map(|i|i+1).unwrap_or(0)).take(2).cloned().collect();}
  if self.shuffle {if self.bag.is_empty(){if self.shuffle_started&&self.repeat==Repeat::Off{return Vec::new();}self.fill_bag();}return self.bag.iter().rev().take(2).filter_map(|i|self.tracks.get(*i).cloned()).collect();}
  let mut upcoming:Vec<_>=self.tracks.iter().skip(self.cursor.map(|i|i+1).unwrap_or(0)).take(2).cloned().collect();
  if upcoming.is_empty()&&self.repeat==Repeat::All{upcoming=self.tracks.iter().take(2).cloned().collect();}upcoming
 }
}
#[cfg(test)] mod tests{
 use super::*;fn t(n:usize)->Track{Track{id:n.to_string(),..Default::default()}}fn q()->Queue{let mut q=Queue::default();q.seed((0..4).map(t).collect(),&t(0));q}
 #[test]fn the_radio_joins_behind_the_rest_and_can_be_taken_out_again(){
  let mut q=q();assert_eq!(q.left(),3);
  q.go_on([t(1),t(8),t(9)]);
  assert_eq!((q.left(),q.tracks.len(),q.is_similar(&t(8)),q.is_similar(&t(1))),(5,6,true,false));
  q.select(4);q.drop_similar();
  assert_eq!(q.tracks.iter().map(|t|t.id.as_str()).collect::<String>(),"01238","the one that plays stays");
  q.seed(vec![t(1)],&t(1));assert!(!q.is_similar(&t(8)));
  // Shuffled, the rest still comes first.
  let mut q=self::q();q.shuffle=true;q.upcoming();assert_eq!(q.left(),3);q.go_on([t(8),t(9)]);
  let order:Vec<_>=std::iter::from_fn(||q.advance(false,true)).map(|t|t.id).collect();
  assert_eq!(order[3..],["8","9"]);assert_eq!(q.left(),0);
 }
 #[test]fn a_radio_that_plays_all_day_forgets_its_beginning(){
  let mut q=q();
  for round in 1..30{q.go_on((0..20).map(|i|t(round*100+i)));for _ in 0..20{q.advance(false,true);}}
  assert!(q.tracks.len()<=221);let now=q.current().unwrap().id.clone();
  let before=q.tracks[q.cursor.unwrap()-1].id.clone();assert_eq!(q.advance(true,false).unwrap().id,before);assert_ne!(now,before);
 }
 #[test]fn explicit_songs_leave_the_queue_but_not_the_one_that_plays(){
  let mut q=Queue::default();let songs:Vec<_>=(0..5).map(|n|Track{id:n.to_string(),explicit:n%2==0,..Default::default()}).collect();
  q.seed(songs.clone(),&songs[2]);q.retain(|t|!t.explicit);
  assert_eq!(q.tracks.iter().map(|t|t.id.as_str()).collect::<Vec<_>>(),["1","2","3"]);assert_eq!(q.current().unwrap().id,"2");
 }
 #[test]
 fn a_player_of_its_own_is_followed() {
  let t=|id:&str|Track{id:id.into(),..Default::default()};
  let ids=|v:Vec<Track>|v.into_iter().map(|t|t.id).collect::<String>();
  let mut q=Queue::default();q.seed(vec![t("a"),t("b"),t("c")],&t("a"));
  assert_eq!(ids(q.ahead()),"abc");
  q.follow(&t("b"));assert_eq!((q.cursor,ids(q.ahead())),(Some(1),"bc".into()));
  q.repeat=Repeat::All;assert_eq!(ids(q.ahead()),"bca");
  q.follow(&t("x"));assert_eq!(q.tracks.iter().map(|t|t.id.as_str()).collect::<String>(),"abxc");assert_eq!(q.current().unwrap().id,"x");
  q.repeat=Repeat::Off;q.toggle_shuffle();
  let order=ids(q.ahead());assert_eq!(order.len(),4);assert!(order.starts_with('x'));
  for id in order.chars().skip(1){q.follow(&t(&id.to_string()));assert_eq!(ids(q.ahead()),order[order.find(id).unwrap()..]);}
  q.add(t("n"),true);assert_eq!(q.ahead()[1].id,"n");
 }
 #[test]fn ordered_auto_end_and_repeat(){let mut q=q();for i in 1..4{assert_eq!(q.advance(false,true).unwrap().id,i.to_string());}assert!(q.advance(false,true).is_none());q.repeat=Repeat::All;assert_eq!(q.advance(false,true).unwrap().id,"0");q.repeat=Repeat::One;assert_eq!(q.advance(false,true).unwrap().id,"0");assert_eq!(q.advance(false,false).unwrap().id,"1");}
 #[test]fn picking_from_another_list_replaces_the_queue(){
  let mut q=Queue::default();
  assert!(!q.play_from((0..4).map(t).collect(),&t(2)));
  // Same list: the queue stays, with songs added to it.
  q.add(t(9),false);
  assert!(q.play_from((0..4).map(t).collect(),&t(1)));
  assert_eq!((q.cursor,q.tracks.len()),(Some(1),5));
  // The song is in the old queue too, but it was picked from another playlist.
  assert!(!q.play_from(vec![t(7),t(1),t(8)],&t(1)));
  assert_eq!(q.tracks.iter().map(|t|t.id.as_str()).collect::<Vec<_>>(),["7","1","8"]);
  assert_eq!(q.advance(false,true).unwrap().id,"8");
  // A song from elsewhere (Recently played): found in the queue, or on its own.
  assert!(q.play_from(vec![t(3)],&t(7)));
  assert!(!q.play_from(vec![t(3)],&t(5)));
  assert_eq!(q.tracks.len(),1);
 }
 #[test]fn reorder_tracks_current_and_preserves_order(){let mut q=q();q.reorder(0,3);assert_eq!(q.cursor,Some(3));assert_eq!(q.tracks[3].id,"0");q.reorder(1,0);assert_eq!(q.cursor,Some(3));q.remove(0);assert_eq!(q.cursor,Some(2));}
 #[test]fn preloading_cannot_restart_an_exhausted_shuffle(){let mut q=q();q.shuffle=true;let mut ids=std::collections::HashSet::from(["0".to_string()]);loop{q.upcoming();let Some(t)=q.advance(false,true)else{break;};assert!(ids.insert(t.id));}assert_eq!(ids.len(),4);}
 #[test]fn warmed_shuffle_track_is_the_one_that_plays(){let mut q=q();q.shuffle=true;let next=q.upcoming()[0].id.clone();assert_eq!(q.advance(false,false).unwrap().id,next);}
 #[test]fn a_playlist_that_is_still_arriving_reaches_the_queue(){
  let list:Vec<_>=(0..4).map(t).collect();
  let mut q=Queue::default();q.play_from(list.clone(),&t(0));
  q.grow(&list,&[t(4),t(5)]);
  assert_eq!(q.tracks.len(),6);
  let longer:Vec<_>=(0..6).map(t).collect();
  assert!(q.play_from(longer.clone(),&t(5)),"still the same list");
  q.grow(&[t(8)],&[t(9)]);
  assert_eq!(q.tracks.len(),6,"another list leaves it alone");
  // Shuffled: the new songs come up once each, and nothing plays twice.
  let mut q=Queue::default();q.shuffle=true;q.play_from(list.clone(),&t(0));q.upcoming();q.advance(false,true);
  q.grow(&list,&[t(4),t(5)]);
  let mut left=0;while q.advance(false,true).is_some(){left+=1;}
  assert_eq!(left,4);
 }
 #[test]fn play_next_overrides_shuffle(){let mut q=q();q.shuffle=true;q.add(t(9),true);assert_eq!(q.advance(false,false).unwrap().id,"9");}
 #[test]fn play_next_and_back(){let mut q=q();q.add(t(9),true);assert_eq!(q.advance(false,false).unwrap().id,"9");assert_eq!(q.advance(true,false).unwrap().id,"0");}
 #[test]fn shuffle_visits_every_track_once(){let mut q=q();q.shuffle=true;let mut ids=std::collections::HashSet::from(["0".to_string()]);while let Some(t)=q.advance(false,true){assert!(ids.insert(t.id));}assert_eq!(ids.len(),4);}
}
