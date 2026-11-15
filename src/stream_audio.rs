//! Progressive M4A decoding: discover the opening stream first, then allow seeks.
use std::{io::{self,Read,Seek,SeekFrom},sync::{Arc,atomic::{AtomicBool,Ordering}},time::Duration};
use symphonia::core::{audio::SampleBuffer,codecs::{Decoder as Codec,DecoderOptions,CODEC_TYPE_NULL},errors::Error,formats::{FormatOptions,FormatReader,SeekMode,SeekTo},io::{MediaSource,MediaSourceStream},meta::MetadataOptions,probe::Hint,units::TimeBase};
struct OpeningReader<R>{inner:R,size:Option<u64>,seeking:Arc<AtomicBool>}
impl<R:Read>Read for OpeningReader<R>{fn read(&mut self,b:&mut[u8])->io::Result<usize>{self.inner.read(b)}}
impl<R:Seek>Seek for OpeningReader<R>{fn seek(&mut self,p:SeekFrom)->io::Result<u64>{self.inner.seek(p)}}
impl<R:Read+Seek+Send+Sync>MediaSource for OpeningReader<R>{fn is_seekable(&self)->bool{self.seeking.load(Ordering::Acquire)}fn byte_len(&self)->Option<u64>{self.size}}
pub struct Decoder{format:Box<dyn FormatReader>,codec:Box<dyn Codec>,track:u32,time_base:Option<TimeBase>,samples:Vec<f32>,index:usize,channels:u16,rate:u32,duration:Option<Duration>,ended:bool}
impl Decoder{
 pub fn new<R:Read+Seek+Send+Sync+'static>(reader:R,size:Option<u64>,duration:f64)->Result<Self,String>{
  let seeking=Arc::new(AtomicBool::new(false));
  let stream=MediaSourceStream::new(Box::new(OpeningReader{inner:reader,size,seeking:seeking.clone()}),Default::default());
  let mut hint=Hint::new();hint.with_extension("m4a");
  // Symphonia's seekable MP4 initialization scans every top-level atom. Treat
  // only discovery as progressive; the same cached/range reader can seek later.
  let format=symphonia::default::get_probe().format(&hint,stream,&FormatOptions{enable_gapless:true,..Default::default()},&MetadataOptions::default()).map_err(|e|e.to_string())?.format;
  seeking.store(size.is_some(),Ordering::Release);
  let track=format.default_track().filter(|t|t.codec_params.codec!=CODEC_TYPE_NULL).or_else(||format.tracks().iter().find(|t|t.codec_params.codec!=CODEC_TYPE_NULL)).ok_or("No audio track")?;
  let id=track.id;let params=track.codec_params.clone();
  let codec=symphonia::default::get_codecs().make(&params,&DecoderOptions::default()).map_err(|e|e.to_string())?;
  let total=params.time_base.zip(params.n_frames).map(|(t,n)|{let t=t.calc_time(n);Duration::from_secs(t.seconds)+Duration::from_secs_f64(t.frac)}).filter(|d|!d.is_zero()).or_else(||if duration>0.{Some(Duration::from_secs_f64(duration))}else{None});
  let mut source=Self{format,codec,track:id,time_base:params.time_base,samples:Vec::new(),index:0,channels:params.channels.map(|c|c.count() as u16).unwrap_or(2),rate:params.sample_rate.unwrap_or(44100),duration:total,ended:false};
  source.fill().map_err(|e|e.to_string())?;Ok(source)
 }
 fn fill(&mut self)->Result<(),Error>{
  loop{
   let packet=self.format.next_packet()?;if packet.track_id()!=self.track{continue;}
   let audio=match self.codec.decode(&packet){Ok(a)=>a,Err(Error::DecodeError(_))=>continue,Err(e)=>return Err(e)};
   self.channels=audio.spec().channels.count() as u16;self.rate=audio.spec().rate;
   let mut converted=SampleBuffer::<f32>::new(audio.capacity() as u64,*audio.spec());converted.copy_interleaved_ref(audio);
   self.samples.clear();self.samples.extend_from_slice(converted.samples());self.index=0;
   if !self.samples.is_empty(){return Ok(());}
  }
 }
}
impl Iterator for Decoder{type Item=f32;fn next(&mut self)->Option<f32>{if self.ended{return None;}if self.index>=self.samples.len(){if self.fill().is_err(){self.ended=true;return None;}}let value=self.samples[self.index];self.index+=1;Some(value)}}
impl rodio::Source for Decoder{
 fn current_span_len(&self)->Option<usize>{Some(self.samples.len())}fn channels(&self)->u16{self.channels}fn sample_rate(&self)->u32{self.rate}fn total_duration(&self)->Option<Duration>{self.duration}
 fn try_seek(&mut self,pos:Duration)->Result<(),rodio::source::SeekError>{
  let pos=self.duration.map(|d|pos.min(d.saturating_sub(Duration::from_millis(1)))).unwrap_or(pos);
  let active_channel=self.index%self.channels.max(1) as usize;
  let at=self.format.seek(SeekMode::Accurate,SeekTo::Time{time:pos.into(),track_id:Some(self.track)}).map_err(|e|rodio::source::SeekError::Other(Box::new(e)))?;
  self.codec.reset();self.samples.clear();self.index=0;self.ended=false;
  let skip=self.time_base.map(|tb|{let t=tb.calc_time(at.required_ts.saturating_sub(at.actual_ts));((t.seconds as f64+t.frac)*self.rate as f64).ceil() as usize*self.channels as usize}).unwrap_or(0);
  for _ in 0..skip+active_channel{if self.next().is_none(){break;}}Ok(())
 }
}

#[cfg(test)]mod tests{
 use super::*;use rodio::Source;use std::io::Cursor;use std::sync::atomic::AtomicU64;
 struct Metered{inner:Cursor<&'static[u8]>,bytes:Arc<AtomicU64>}
 impl Read for Metered{fn read(&mut self,b:&mut[u8])->io::Result<usize>{let n=self.inner.read(b)?;self.bytes.fetch_add(n as u64,Ordering::Relaxed);Ok(n)}}
 impl Seek for Metered{fn seek(&mut self,p:SeekFrom)->io::Result<u64>{self.inner.seek(p)}}
 #[test]fn starts_without_reading_the_tail_and_preserves_audio(){
  let data=include_bytes!("../tests/fixtures/startup-tone.m4a");let bytes=Arc::new(AtomicU64::new(0));let reader=Metered{inner:Cursor::new(data.as_slice()),bytes:bytes.clone()};
  let mut fast=Decoder::new(reader,Some(data.len() as u64),20.).unwrap();assert!(bytes.load(Ordering::Relaxed)<(data.len()/2) as u64,"startup consumed too much of the file");
  let mut normal=rodio::Decoder::builder().with_data(Cursor::new(data.as_slice())).with_byte_len(data.len() as u64).with_hint("m4a").build().unwrap();
  for _ in 0..8192{assert!((fast.next().unwrap()-normal.next().unwrap()).abs()<0.00001);}
  assert_eq!(fast.channels(),2);assert_eq!(fast.sample_rate(),44100);
  for seconds in [15,1]{fast.try_seek(Duration::from_secs(seconds)).unwrap();normal.try_seek(Duration::from_secs(seconds)).unwrap();for _ in 0..4096{assert!((fast.next().unwrap()-normal.next().unwrap()).abs()<0.00001,"seek samples differ");}}
 }
 #[test]fn complete_stream_does_not_stop_early(){let data=include_bytes!("../tests/fixtures/startup-tone.m4a");let decoder=Decoder::new(Cursor::new(data.as_slice()),Some(data.len() as u64),20.).unwrap();let count=decoder.count();assert!(count>44100*2*19);assert!(count<44100*2*21);}
}
