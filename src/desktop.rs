//! Windows media keys / lock-screen metadata and taskbar thumbnail transport.
use crate::model::Snapshot;
use raw_window_handle::{HasWindowHandle,RawWindowHandle};
use souvlaki::{MediaControls,MediaControlEvent,MediaMetadata,MediaPlayback,MediaPosition,PlatformConfig,SeekDirection};
use std::{sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant}};
use windows::Win32::{Foundation::{HWND,WPARAM,LPARAM,LRESULT},System::Com::{CoCreateInstance,CoInitializeEx,CoUninitialize,CLSCTX_INPROC_SERVER,COINIT_APARTMENTTHREADED},UI::{Shell::*,WindowsAndMessaging::*}};
#[derive(Clone,Copy,Debug,PartialEq)]pub enum Action{Play,Pause,Toggle,Next,Previous,Stop,Seek(f64),SeekBy(f64)}
struct ComGuard(bool);impl Drop for ComGuard{fn drop(&mut self){if self.0{unsafe{CoUninitialize();}}}}
type Callback=Arc<dyn Fn(Action)+Send+Sync>;
struct Hook{callback:Callback,recreated:Arc<AtomicBool>,created_message:u32}
pub struct Integration{controls:MediaControls,taskbar:Option<ITaskbarList3>,hwnd:HWND,hook:Box<Hook>,icons:[HICON;4],added:bool,checked:Instant,last_key:String,last_playback:Option<bool>,last_tick:Instant,report:Option<std::path::PathBuf>,_com_owned:ComGuard}
fn taskbar_action(wparam:usize)->Option<Action>{if (wparam>>16)&0xffff!=0x1800{return None;}match wparam&0xffff{0x5101=>Some(Action::Previous),0x5102=>Some(Action::Toggle),0x5103=>Some(Action::Next),_=>None}}
unsafe extern "system" fn subclass(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM,_id:usize,data:usize)->LRESULT{
 let hook=&*(data as *const Hook);
 if msg==hook.created_message{hook.recreated.store(true,Ordering::Relaxed);}
 if msg==WM_COMMAND{if let Some(action)=taskbar_action(wp.0){(hook.callback)(action);return LRESULT(0);}}
 if msg==WM_NCDESTROY{let _=RemoveWindowSubclass(hwnd,Some(subclass),0x4e4947);}
 DefSubclassProc(hwnd,msg,wp,lp)
}
fn icon(kind:usize)->Result<HICON,String>{
 let mut pixels=[0u8;16*16*4];let mut mask=[255u8;32];
 for y in 2..14usize{for x in 2..14usize{
  let lit=match kind{0=>(x==3||x==4)||(x>=6&&x<=12&&(y as i32-8).abs()<=12-x as i32),1=>x>=5&&x<=12&&(y as i32-8).abs()<=((12-x) as i32)/2,2=>(x>=4&&x<=6)||(x>=10&&x<=12),_=>(x==11||x==12)||(x>=3&&x<=9&&(y as i32-8).abs()<=x as i32-3)};
  if lit{let i=(y*16+x)*4;pixels[i..i+4].copy_from_slice(&[240,240,240,255]);mask[y*2+x/8]&=!(0x80>>(x%8));}
 }}
 unsafe{CreateIcon(None,16,16,1,32,mask.as_ptr(),pixels.as_ptr()).map_err(|e|e.to_string())}
}
impl Integration{
 /// The window the media controls belong to.
 pub fn window(&self)->isize{self.hwnd.0 as isize}
 pub fn new(cc:&eframe::CreationContext<'_>,callback:impl Fn(Action)+Send+Sync+'static)->Result<Self,String>{
  let com_owned=ComGuard(unsafe{CoInitializeEx(None,COINIT_APARTMENTTHREADED).is_ok()});
  let raw=cc.window_handle().map_err(|e|e.to_string())?.as_raw();
  let RawWindowHandle::Win32(handle)=raw else{return Err("Not a Windows window".into());};let hwnd=HWND(handle.hwnd.get() as *mut _);
  let mut controls=MediaControls::new(PlatformConfig{dbus_name:"skewplay",display_name:"SkewPlay",hwnd:Some(hwnd.0)}).map_err(|e|e.to_string())?;
  let callback:Callback=Arc::new(callback);let events=callback.clone();
  controls.attach(move|event|{let action=match event{
   MediaControlEvent::Play=>Some(Action::Play),MediaControlEvent::Pause=>Some(Action::Pause),MediaControlEvent::Toggle=>Some(Action::Toggle),MediaControlEvent::Next=>Some(Action::Next),MediaControlEvent::Previous=>Some(Action::Previous),MediaControlEvent::Stop=>Some(Action::Stop),MediaControlEvent::SetPosition(p)=>Some(Action::Seek(p.0.as_secs_f64())),MediaControlEvent::Seek(d)=>Some(Action::SeekBy(if d==SeekDirection::Forward{10.}else{-10.})),MediaControlEvent::SeekBy(d,t)=>Some(Action::SeekBy(t.as_secs_f64()*if d==SeekDirection::Forward{1.}else{-1.})),_=>None};if let Some(a)=action{events(a);}}).map_err(|e|e.to_string())?;
  let taskbar:Option<ITaskbarList3>=unsafe{CoCreateInstance(&TaskbarList,None,CLSCTX_INPROC_SERVER).ok()};if let Some(t)=&taskbar{let _=unsafe{t.HrInit()};}
  let recreated=Arc::new(AtomicBool::new(false));let created_message=unsafe{RegisterWindowMessageW(windows::core::w!("TaskbarButtonCreated"))};
  let mut hook=Box::new(Hook{callback,recreated,created_message});
  let icons=[icon(0)?,icon(1)?,icon(2)?,icon(3)?];
  if !unsafe{SetWindowSubclass(hwnd,Some(subclass),0x4e4947,(&mut *hook as *mut Hook) as usize)}.as_bool(){for i in icons{let _=unsafe{DestroyIcon(i)};}return Err("Could not attach taskbar actions".into());}
  let args:Vec<_>=std::env::args().collect();let report=args.iter().position(|a|a=="--integration-report").and_then(|i|args.get(i+1)).map(std::path::PathBuf::from);
  Ok(Self{controls,taskbar,hwnd,hook,icons,report,added:false,checked:Instant::now()-Duration::from_secs(2),last_key:String::new(),last_playback:None,last_tick:Instant::now()-Duration::from_secs(2),_com_owned:com_owned})
 }
 fn buttons(&self,playing:bool,enabled:bool)->[THUMBBUTTON;3]{
  std::array::from_fn(|i|{let mut b=THUMBBUTTON::default();b.dwMask=THB_ICON|THB_TOOLTIP|THB_FLAGS;b.iId=0x5101+i as u32;b.hIcon=self.icons[match i{0=>0,1=>if playing{2}else{1},_=>3}];b.dwFlags=if enabled{THBF_ENABLED}else{THBF_DISABLED};let label=match i{0=>"Previous",1=>if playing{"Pause"}else{"Play"},_=>"Next"};for (out,v) in b.szTip.iter_mut().zip(label.encode_utf16()){*out=v;}b})
 }
 pub fn update(&mut self,s:&Snapshot){
  if self.hook.recreated.swap(false,Ordering::Relaxed){self.added=false;}
  let changed=self.last_playback!=Some(s.playing);
  if self.checked.elapsed()>Duration::from_secs(1)||changed{
   self.checked=Instant::now();if let Some(t)=&self.taskbar{let buttons=self.buttons(s.playing,s.current.is_some());if !self.added{self.added=unsafe{t.ThumbBarAddButtons(self.hwnd,&buttons)}.is_ok();}else{let _=unsafe{t.ThumbBarUpdateButtons(self.hwnd,&buttons)};}}
  }
  if let Some(path)=&self.report{let _=std::fs::write(path,serde_json::json!({"media_controls":true,"taskbar_buttons":self.added}).to_string());if self.added{self.report=None;}}
  let key=s.current.as_ref().map(|t|format!("{}:{}:{}:{}",t.id,t.title,t.artist,s.duration as u64)).unwrap_or_default();
  if key!=self.last_key{if let Some(track)=&s.current{let(title,_)=crate::lyrics::clean(track);let artist=crate::presentation::artist(track);let _=self.controls.set_metadata(MediaMetadata{title:Some(&title),artist:Some(&artist),cover_url:Some(track.image.as_str()).filter(|i|i.starts_with("http")),duration:if s.duration>0.{Some(Duration::from_secs_f64(s.duration))}else{None},..Default::default()});}self.last_key=key;}
  if changed||self.last_tick.elapsed()>Duration::from_millis(500){self.last_tick=Instant::now();let progress=Some(MediaPosition(Duration::from_secs_f64(s.position.max(0.))));let status=if s.current.is_none(){MediaPlayback::Stopped}else if s.playing{MediaPlayback::Playing{progress}}else{MediaPlayback::Paused{progress}};let _=self.controls.set_playback(status);self.last_playback=Some(s.playing);}
 }
}
impl Drop for Integration{fn drop(&mut self){unsafe{let _=RemoveWindowSubclass(self.hwnd,Some(subclass),0x4e4947);for i in self.icons{let _=DestroyIcon(i);}}}}
#[cfg(test)]mod tests{use super::*;#[test]fn taskbar_ignores_unrelated_commands(){assert_eq!(taskbar_action(0x18005102),Some(Action::Toggle));assert_eq!(taskbar_action(0x18005101),Some(Action::Previous));assert_eq!(taskbar_action(0x18005103),Some(Action::Next));assert_eq!(taskbar_action(0x5102),None);assert_eq!(taskbar_action(0x18009999),None);}}
