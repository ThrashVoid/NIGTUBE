//! Browser connection. Login cookies stay in the browser; only music data and controls cross this pipe.
use serde_json::{json,Value};
use std::{collections::HashMap,io::{self,Read,Write},net::{TcpListener,TcpStream},sync::{mpsc,Mutex,OnceLock,atomic::{AtomicBool,AtomicU64,Ordering}},time::{Duration,Instant}};
const MAX_FRAME:usize=8*1024*1024;
struct Bridge { tx:Mutex<Option<mpsc::Sender<Value>>>, pending:Mutex<HashMap<u64,mpsc::Sender<Result<Value,String>>>>, next:AtomicU64, connection:AtomicU64, active:AtomicBool, enabled:AtomicBool, preferred:AtomicBool, seen:Mutex<Instant>, profile:Mutex<String> }
static BRIDGE:OnceLock<Bridge>=OnceLock::new();
fn settings_path()->std::path::PathBuf{dirs::data_local_dir().unwrap_or_default().join("NIGTUBE-Rust/browser-bridge-mode.json")}
fn state()->&'static Bridge{BRIDGE.get_or_init(||{
 let settings:Value=if cfg!(test){Value::Null}else{std::fs::read(settings_path()).ok().and_then(|v|serde_json::from_slice(&v).ok()).unwrap_or(Value::Null)};
 Bridge{tx:Mutex::new(None),pending:Mutex::new(HashMap::new()),next:AtomicU64::new(1),connection:AtomicU64::new(0),active:AtomicBool::new(false),enabled:AtomicBool::new(settings["enabled"].as_bool().unwrap_or(true)),preferred:AtomicBool::new(settings["preferred"].as_bool().unwrap_or(false)),seen:Mutex::new(Instant::now()-Duration::from_secs(60)),profile:Mutex::new(String::new())}
})}
fn save_settings(){if !cfg!(test){let b=state();let _=std::fs::write(settings_path(),json!({"enabled":b.enabled.load(Ordering::SeqCst),"preferred":b.preferred.load(Ordering::SeqCst)}).to_string());}}
pub fn preferred()->bool{state().preferred.load(Ordering::SeqCst)}

fn rendezvous()->std::path::PathBuf{dirs::data_local_dir().unwrap_or_default().join("NIGTUBE-Rust/browser-bridge.json")}
fn read_frame(reader:&mut impl Read)->io::Result<Value>{let mut len=[0;4];reader.read_exact(&mut len)?;let len=u32::from_le_bytes(len) as usize;if len==0||len>MAX_FRAME{return Err(io::Error::new(io::ErrorKind::InvalidData,"Invalid bridge message size"));}let mut bytes=vec![0;len];reader.read_exact(&mut bytes)?;serde_json::from_slice(&bytes).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"Invalid bridge JSON"))}
fn write_frame(writer:&mut impl Write,value:&Value)->io::Result<()>{let bytes=serde_json::to_vec(value)?;if bytes.len()>MAX_FRAME{return Err(io::Error::new(io::ErrorKind::InvalidData,"Bridge message too large"));}writer.write_all(&(bytes.len() as u32).to_le_bytes())?;writer.write_all(&bytes)?;writer.flush()}
pub fn extension_id()->String{use sha2::Digest;use base64::Engine;let manifest:Value=serde_json::from_str(include_str!("../browser-bridge/manifest.json")).unwrap();let key=base64::engine::general_purpose::STANDARD.decode(manifest["key"].as_str().unwrap()).unwrap();sha2::Sha256::digest(key)[..16].iter().flat_map(|b|[(b>>4),b&15]).map(|n|(b'a'+n)as char).collect()}
pub fn host_requested()->bool{std::env::args().skip(1).any(|arg|arg.starts_with("chrome-extension://"))}
pub fn run_host()->io::Result<()>{
 let origin=format!("chrome-extension://{}/",extension_id());
 if !std::env::args().any(|a|a==origin){return Err(io::Error::new(io::ErrorKind::PermissionDenied,"Unknown extension"));}
 let config:Value=serde_json::from_slice(&std::fs::read(rendezvous())?)?;
 let port=config["port"].as_u64().filter(|p|*p>0&&*p<=65535).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"Invalid bridge address"))? as u16;
 let mut socket=TcpStream::connect_timeout(&std::net::SocketAddr::from(([127,0,0,1],port)),Duration::from_secs(2))?;socket.set_nodelay(true)?;
 write_frame(&mut socket,&json!({"token":config["token"]}))?;
 let mut out_socket=socket.try_clone()?;
 std::thread::spawn(move||{let mut input=io::stdin().lock();while let Ok(value)=read_frame(&mut input){if write_frame(&mut out_socket,&value).is_err(){break;}}let _=out_socket.shutdown(std::net::Shutdown::Both);});
 let mut output=io::stdout().lock();while let Ok(value)=read_frame(&mut socket){write_frame(&mut output,&value)?;}Ok(())
}
pub fn init()->Result<(),String>{
 use rand::RngCore;use base64::Engine;
 let listener=TcpListener::bind(("127.0.0.1",0)).map_err(|e|e.to_string())?;
 let mut bytes=[0;32];rand::thread_rng().fill_bytes(&mut bytes);let token=base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
 let path=rendezvous();std::fs::create_dir_all(path.parent().unwrap()).map_err(|e|e.to_string())?;
 std::fs::write(path,json!({"port":listener.local_addr().unwrap().port(),"token":token}).to_string()).map_err(|e|e.to_string())?;
 state();std::thread::spawn(move||{for socket in listener.incoming().flatten(){let token=token.clone();std::thread::spawn(move||serve(socket,&token));}});Ok(())
}
fn serve(mut socket:TcpStream,token:&str){
 let _=socket.set_read_timeout(Some(Duration::from_secs(10)));let _=socket.set_nodelay(true);
 if read_frame(&mut socket).ok().and_then(|v|v["token"].as_str().map(str::to_owned)).as_deref()!=Some(token){return;}
 let b=state();if !b.enabled.load(Ordering::SeqCst){return;}let connection=b.connection.fetch_add(1,Ordering::SeqCst)+1;
 b.preferred.store(true,Ordering::SeqCst);save_settings();
 let (tx,rx)=mpsc::channel();*b.tx.lock().unwrap()=Some(tx);
 let Ok(mut writer)=socket.try_clone() else{return;};let _=writer.set_write_timeout(Some(Duration::from_secs(5)));
 std::thread::spawn(move||{loop{if state().connection.load(Ordering::SeqCst)!=connection{break;}match rx.recv_timeout(Duration::from_secs(2)){Ok(value)=>if write_frame(&mut writer,&value).is_err(){break;},Err(mpsc::RecvTimeoutError::Timeout)=>continue,Err(_)=>break}}let _=writer.shutdown(std::net::Shutdown::Both);});
 while let Ok(value)=read_frame(&mut socket){
  if b.connection.load(Ordering::SeqCst)!=connection{break;}
  *b.seen.lock().unwrap()=Instant::now();
  match value["kind"].as_str(){
   Some("result")=>{if let Some(id)=value["request"].as_u64(){if let Some(reply)=b.pending.lock().unwrap().remove(&id){let result=if let Some(error)=value["error"].as_str(){Err(error.chars().take(300).collect())}else{Ok(value["value"].clone())};let _=reply.send(result);}}},
   Some("status")=>{let profile=value["profile"].as_str().unwrap_or("");*b.profile.lock().unwrap()=profile.chars().take(200).collect();if b.active.load(Ordering::SeqCst){crate::native::browser_event(&value);}},
   Some("error")=>{if b.active.load(Ordering::SeqCst){crate::native::browser_event(&value);}},_=>{}
  }
 }
 if b.connection.load(Ordering::SeqCst)==connection{
  *b.tx.lock().unwrap()=None;*b.profile.lock().unwrap()=String::new();
  for (_,reply)in b.pending.lock().unwrap().drain(){let _=reply.send(Err("Music browser disconnected. Reopen your Music tab.".into()));}
  if b.active.swap(false,Ordering::SeqCst){crate::native::browser_disconnected();}
 }
}
pub fn connected()->bool{let b=state();b.enabled.load(Ordering::SeqCst)&&b.tx.lock().unwrap().is_some()&&b.seen.lock().unwrap().elapsed()<Duration::from_secs(8)}
pub fn enable(){state().enabled.store(true,Ordering::SeqCst);state().preferred.store(true,Ordering::SeqCst);save_settings();}
pub fn legacy(){disconnect();state().preferred.store(false,Ordering::SeqCst);save_settings();}
pub fn disconnect(){
 let b=state();if active(){let _=control("pause",Value::Null);}
 b.active.store(false,Ordering::SeqCst);b.enabled.store(false,Ordering::SeqCst);
 save_settings();b.connection.fetch_add(1,Ordering::SeqCst);*b.tx.lock().unwrap()=None;*b.profile.lock().unwrap()=String::new();
 for(_,reply)in b.pending.lock().unwrap().drain(){let _=reply.send(Err("Browser connection disconnected".into()));}
}
pub fn profile()->String{state().profile.lock().unwrap().clone()}
pub fn active()->bool{state().active.load(Ordering::SeqCst)}
pub fn set_active(value:bool){state().active.store(value,Ordering::SeqCst);}
fn send(value:Value)->Result<(),String>{state().tx.lock().unwrap().as_ref().ok_or("Open your Music tab and connect the NIGTUBE extension.")?.send(value).map_err(|_|"Music browser disconnected.".into())}
pub fn control(action:&str,value:Value)->Result<(),String>{send(json!({"kind":"command","action":action,"value":value}))}
pub fn request(route:&str,body:Value)->Result<Value,String>{
 if !connected(){return Err("Music browser is not connected.".into());}
 let b=state();let id=b.next.fetch_add(1,Ordering::SeqCst);let(tx,rx)=mpsc::channel();b.pending.lock().unwrap().insert(id,tx);
 let result=send(json!({"kind":"request","request":id,"route":route,"body":body})).and_then(|_|rx.recv_timeout(Duration::from_secs(20)).map_err(|_|"Music browser request timed out. Check your Music tab.".into()).and_then(|v|v));
 b.pending.lock().unwrap().remove(&id);result
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn framing_handles_fragmented_messages_and_rejects_oversized_input(){let mut bytes=Vec::new();write_frame(&mut bytes,&json!({"kind":"command","value":"🎵"})).unwrap();write_frame(&mut bytes,&json!({"kind":"status"})).unwrap();let mut reader=io::Cursor::new(bytes);assert_eq!(read_frame(&mut reader).unwrap()["value"],"🎵");assert_eq!(read_frame(&mut reader).unwrap()["kind"],"status");assert!(read_frame(&mut io::Cursor::new((MAX_FRAME as u32+1).to_le_bytes())).is_err());assert!(read_frame(&mut io::Cursor::new([0u8;4])).is_err());}
 #[test]fn authenticated_transport_matches_replies_and_fails_pending_work_on_disconnect(){
  let listener=TcpListener::bind(("127.0.0.1",0)).unwrap();let address=listener.local_addr().unwrap();
  let server=std::thread::spawn(move||{let(socket,_)=listener.accept().unwrap();serve(socket,"test-token");});
  let mut client=TcpStream::connect(address).unwrap();client.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
  write_frame(&mut client,&json!({"token":"test-token"})).unwrap();
  write_frame(&mut client,&json!({"kind":"status","profile":"Test profile"})).unwrap();
  let started=Instant::now();while !connected(){assert!(started.elapsed()<Duration::from_secs(2));std::thread::sleep(Duration::from_millis(5));}
  let request_thread=std::thread::spawn(||request("browse",json!({"browseId":"FEmusic_home"})));
  let message=read_frame(&mut client).unwrap();assert_eq!(message["route"],"browse");let id=message["request"].as_u64().unwrap();
  write_frame(&mut client,&json!({"kind":"result","request":id+1,"value":"wrong"})).unwrap();
  write_frame(&mut client,&json!({"kind":"result","request":id,"value":{"verified":true}})).unwrap();
  assert_eq!(request_thread.join().unwrap().unwrap()["verified"],true);
  let pending=std::thread::spawn(||request("browse",json!({})));
  let _=read_frame(&mut client).unwrap();client.shutdown(std::net::Shutdown::Both).unwrap();
  assert!(pending.join().unwrap().is_err());server.join().unwrap();assert!(!connected());
  let listener=TcpListener::bind(("127.0.0.1",0)).unwrap();let address=listener.local_addr().unwrap();
  let server=std::thread::spawn(move||{let(socket,_)=listener.accept().unwrap();serve(socket,"correct-token");});
  let mut rejected=TcpStream::connect(address).unwrap();write_frame(&mut rejected,&json!({"token":"wrong-token"})).unwrap();server.join().unwrap();assert!(!connected());
 }
 #[test]fn extension_identity_matches_chromium_format(){let id=extension_id();assert_eq!(id.len(),32);assert!(id.bytes().all(|b|(b'a'..=b'p').contains(&b)));}
}

pub fn start_check(){
 let args:Vec<_>=std::env::args().collect();
 let Some(path)=args.iter().position(|a|a=="--bridge-check").and_then(|i|args.get(i+1)).cloned() else{return;};
 std::thread::spawn(move||{
  let result=(||->Result<Value,String>{
   let waiting=Instant::now();while !connected()||profile().is_empty(){if waiting.elapsed()>Duration::from_secs(180){return Err("Waiting for a signed-in Music browser extension".into());}std::thread::sleep(Duration::from_millis(200));}
   let home=crate::music::home()?;
   let saved=crate::native::snapshot().volume;
   let jobs=crate::native::snapshot().jobs;
   let mut choices=home.shelves.iter().flat_map(|s|&s.tracks).filter(|t|crate::native::valid_id(&t.id)&&!jobs.iter().any(|j|j.track.id==t.id&&j.status=="completed"));
   let mut track=choices.next().cloned().ok_or("No online Home track for browser check")?;
   let mut second=choices.find(|t|t.id!=track.id).cloned().ok_or("No second online Home track for browser check")?;
   let second_id=second.id.clone();track.title="Browser bridge check".into();second.title="Browser bridge check".into();
   let wait=|test:&dyn Fn(&crate::model::Snapshot)->bool|->Result<(),String>{let t=Instant::now();loop{let snapshot=crate::native::snapshot();if test(&snapshot){return Ok(());}if !snapshot.error.is_empty(){return Err(snapshot.error);}if t.elapsed()>Duration::from_secs(25){return Err("Browser playback check timed out".into());}std::thread::sleep(Duration::from_millis(50));}};
   let started=Instant::now();
   // Mute before requesting a track, without changing the saved NIGTUBE gain.
   control("volume",json!(0))?;
   crate::native::play(track,None);
   control("volume",json!(0))?;
   let checked=(||->Result<Value,String>{
    wait(&|s|s.playing&&!s.preparing&&s.position>0.1)?;let startup=started.elapsed().as_millis();
    crate::native::set_playing(false);wait(&|s|!s.playing&&!s.preparing)?;
    crate::native::seek(30.);crate::native::set_playing(true);wait(&|s|s.playing&&s.position>=30.)?;
    crate::native::set_playing(false);wait(&|s|!s.playing)?;
    control("volume",json!(25))?;
    let volume_wait=Instant::now();loop{let status=request("player/status",json!({}))?;if status["volume"].as_f64().is_some_and(|v|(v-25.).abs()<1.){break;}if volume_wait.elapsed()>Duration::from_secs(3){return Err("Browser volume did not reach 25%".into());}}
    let started=Instant::now();crate::native::play(second,None);control("volume",json!(0))?;
    wait(&|s|s.playing&&!s.preparing&&s.current.as_ref().is_some_and(|t|t.id==second_id)&&s.position>0.1)?;
    let switch=started.elapsed().as_millis();crate::native::set_playing(false);wait(&|s|!s.playing)?;
    Ok(json!({"complete":true,"route":"browser","home_shelves":home.shelves.len(),"profile":home.profile,"startup_ms":startup,"song_switch_ms":switch,"pause_seek_resume":true,"volume_verified":true}))
   })();
   let _=control("pause",Value::Null);let _=control("volume",json!(saved*100.));checked
  })();
  let value=match result{Ok(value)=>value,Err(error)=>json!({"complete":false,"error":error})};
  let _=std::fs::write(path,value.to_string());
 });
}
