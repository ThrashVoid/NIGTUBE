use std::{collections::HashMap,time::{Duration,Instant}};
/// Debounced, bounded autocomplete state. Only one online request is in flight.
pub struct Suggestions {
 pub items:Vec<String>,pub selected:Option<usize>,pub open:bool,
 query:String,local:Vec<String>,remote:Vec<String>,recent:Vec<String>,cache:HashMap<String,Vec<String>>,
 pub generation:u64,edited:Instant,requested:Option<u64>,flight:Option<u64>,
}
impl Default for Suggestions{fn default()->Self{Self{items:Vec::new(),selected:None,open:false,query:String::new(),local:Vec::new(),remote:Vec::new(),recent:Vec::new(),cache:HashMap::new(),generation:0,edited:Instant::now(),requested:None,flight:None}}}
impl Suggestions{
 pub fn edit(&mut self,query:&str,local:Vec<String>,now:Instant){self.query=query.trim().to_owned();self.local=local;self.generation=self.generation.wrapping_add(1);self.edited=now;self.requested=None;self.selected=None;self.open=true;self.remote=self.cache.get(&self.query.to_lowercase()).cloned().unwrap_or_default();if !self.remote.is_empty(){self.requested=Some(self.generation);}self.rebuild();}
 fn rebuild(&mut self){let q=self.query.to_lowercase();let mut seen=std::collections::HashSet::new();let candidates:Vec<_>=if q.is_empty(){self.recent.clone()}else{self.remote.iter().chain(self.recent.iter().filter(|t|t.to_lowercase().contains(&q))).chain(self.local.iter().filter(|t|t.to_lowercase().contains(&q))).cloned().chain(std::iter::once(self.query.clone())).collect()};self.items=candidates.into_iter().map(|t|t.trim().to_owned()).filter(|t|!t.is_empty()&&seen.insert(t.to_lowercase())).take(7).collect();if self.selected.is_some_and(|i|i>=self.items.len()){self.selected=None;}}
 pub fn request(&mut self,now:Instant,online:bool)->Option<(u64,String)>{if !self.open||!online||self.query.chars().count()<2||self.flight.is_some()||self.requested==Some(self.generation)||now.saturating_duration_since(self.edited)<Duration::from_millis(250){return None;}self.flight=Some(self.generation);self.requested=Some(self.generation);Some((self.generation,self.query.clone()))}
 /// How long until the typed words are looked up, if they still need to be.
 pub fn due(&self,now:Instant)->Option<Duration>{if !self.open||self.query.chars().count()<2||self.flight.is_some()||self.requested==Some(self.generation){return None;}Some(Duration::from_millis(255).saturating_sub(now.saturating_duration_since(self.edited)).max(Duration::from_millis(10)))}
 pub fn receive(&mut self,generation:u64,result:Result<Vec<String>,String>){if self.flight==Some(generation){self.flight=None;}if generation!=self.generation{return;}if let Ok(items)=result{if self.cache.len()>=32{self.cache.clear();}self.cache.insert(self.query.to_lowercase(),items.clone());self.remote=items;let selected=self.selected.and_then(|i|self.items.get(i)).cloned();self.rebuild();self.selected=selected.and_then(|s|self.items.iter().position(|t|t==&s));}}
 pub fn step(&mut self,back:bool){let n=self.items.len();if n==0{return;}self.selected=Some(match self.selected{None=>if back{n-1}else{0},Some(i)=>if back{(i+n-1)%n}else{(i+1)%n}});}
 pub fn chosen(&self)->Option<String>{self.selected.and_then(|i|self.items.get(i)).cloned()}
 pub fn remember(&mut self,query:&str){let q=query.trim();if q.is_empty(){return;}self.recent.retain(|s|!s.eq_ignore_ascii_case(q));self.recent.insert(0,q.into());self.recent.truncate(12);self.open=false;}
 pub fn clear_account(&mut self){self.cache.clear();self.remote.clear();self.recent.clear();self.generation=self.generation.wrapping_add(1);self.requested=None;self.open=false;}
 pub fn loading(&self)->bool{self.flight==Some(self.generation)}
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn debounce_and_single_request(){let now=Instant::now();let mut s=Suggestions::default();s.edit("shape",vec![],now);assert!(s.request(now,true).is_none());let(g,_)=s.request(now+Duration::from_millis(251),true).unwrap();s.edit("shape of",vec![],now);assert!(s.request(now+Duration::from_secs(1),true).is_none());s.receive(g,Ok(vec!["old reply".into()]));assert!(!s.items.contains(&"old reply".into()));assert!(s.request(now+Duration::from_secs(1),true).is_some());}
 #[test]fn unicode_local_matches_and_dedup(){let mut s=Suggestions::default();s.edit("बर",vec!["बरसात".into(),"बरसात".into(),"Other".into()],Instant::now());assert_eq!(s.items,vec!["बरसात","बर"]);}
 #[test]fn keyboard_wraps_and_empty_search_has_recent(){let mut s=Suggestions::default();s.remember("Shape of You");s.remember("Faded");s.edit("",vec![],Instant::now());s.step(true);assert_eq!(s.chosen().unwrap(),"Shape of You");s.step(false);assert_eq!(s.chosen().unwrap(),"Faded");}
 #[test]fn closed_popup_stays_closed_and_cache_reused(){let now=Instant::now();let mut s=Suggestions::default();s.edit("fade",vec![],now);let(g,_)=s.request(now+Duration::from_secs(1),true).unwrap();s.open=false;s.receive(g,Ok(vec!["faded".into()]));assert!(!s.open);s.edit("fade",vec![],now);assert!(s.items.contains(&"faded".into()));assert!(s.request(now+Duration::from_secs(1),true).is_none());}
}
