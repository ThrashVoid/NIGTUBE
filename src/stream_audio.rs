//! Decodes a song while it is still on its way from the network. YouTube's M4A files come in
//! pieces of about ten seconds, listed in an index at the start: with that, any place in a song
//! is a single request away. (The decoder library on its own asks for every piece on the way to
//! it, one after the other.)
use crate::feed::{Breaker, Decode};
use crate::hold::Hold;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use symphonia::core::{
    audio::SampleBuffer, codecs::{Decoder as Codec, DecoderOptions, CODEC_TYPE_NULL}, errors::Error,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo}, io::{MediaSource, MediaSourceStream},
    meta::MetadataOptions, probe::Hint, units::{Time, TimeBase},
};

pub trait File: Read + Seek + Send + Sync {}
impl<T: Read + Seek + Send + Sync> File for T {}
type SharedFile = Arc<Mutex<Box<dyn File>>>;

/// Where the pieces of a file begin.
struct Index {
    /// Everything before the first piece: what kind of sound it is, and the index itself.
    head: Arc<[u8]>,
    /// Each piece's first byte, and the seconds of sound before it.
    pieces: Vec<(u64, f64)>,
}
impl Index {
    /// Reads the index from the start of a file, if it has one there.
    fn read(file: &mut dyn File) -> Option<Self> {
        const MOST: usize = 4 << 20;
        let mut head = Vec::new();
        let mut take = |head: &mut Vec<u8>, bytes: usize| {
            let at = head.len();
            if at + bytes > MOST { return None; }
            head.resize(at + bytes, 0);
            file.read_exact(&mut head[at..]).ok()
        };
        loop {
            let start = head.len();
            take(&mut head, 8)?;
            let size = u32::from_be_bytes(head[start..start + 4].try_into().ok()?) as usize;
            let kind = head[start + 4..].to_vec();
            if kind == b"moof" || kind == b"mdat" { return None; }
            take(&mut head, size.checked_sub(8)?)?;
            if kind == b"sidx" {
                let pieces = Self::pieces(&head[start + 8..], head.len() as u64)?;
                return Some(Self { head: head.into(), pieces });
            }
        }
    }
    /// The pieces listed in an index (ISO 14496-12, "sidx") that ends at byte `end`.
    fn pieces(list: &[u8], end: u64) -> Option<Vec<(u64, f64)>> {
        let number = |at: usize| Some(u32::from_be_bytes(list.get(at..at + 4)?.try_into().ok()?));
        let long = list.first()? == &1;
        let scale = number(8).filter(|s| *s > 0)? as f64;
        let gap = if long { (number(20)? as u64) << 32 | number(24)? as u64 } else { number(16)? as u64 };
        let first = if long { 28 } else { 20 };
        let (mut byte, mut time) = (end + gap, 0u64);
        let mut pieces = Vec::new();
        for i in 0..(number(first)? & 0xffff) as usize {
            let (size, length) = (number(first + 4 + 12 * i)?, number(first + 8 + 12 * i)?);
            // The first bit marks an index of indexes.
            if size >> 31 != 0 { return None; }
            pieces.push((byte, time as f64 / scale));
            byte += size as u64;
            time += length as u64;
        }
        (!pieces.is_empty()).then_some(pieces)
    }
    /// The piece that has this moment of the song.
    fn find(&self, moment: f64) -> (u64, f64) {
        self.pieces[self.pieces.partition_point(|(_, start)| *start <= moment).saturating_sub(1)]
    }
}

/// The file as the decoder library sees it: `head`, then whatever follows in `file`.
struct View { file: SharedFile, head: Arc<[u8]>, at: usize, size: Option<u64>, seekable: Arc<AtomicBool> }
impl Read for View {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let head = &self.head[self.at..];
        if head.is_empty() { return self.file.hold().read(out); }
        let bytes = head.len().min(out.len());
        out[..bytes].copy_from_slice(&head[..bytes]);
        self.at += bytes;
        Ok(bytes)
    }
}
impl Seek for View {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        if !self.head.is_empty() { return Err(io::ErrorKind::Unsupported.into()); }
        self.file.hold().seek(to)
    }
}
impl MediaSource for View {
    fn is_seekable(&self) -> bool { self.seekable.load(Ordering::Acquire) }
    fn byte_len(&self) -> Option<u64> { self.size }
}

pub struct Decoder {
    file: SharedFile,
    index: Option<Index>,
    format: Box<dyn FormatReader>,
    codec: Box<dyn Codec>,
    track: u32,
    time_base: Option<TimeBase>,
    channels: usize,
    rate: u32,
    /// In seconds; 0 if unknown.
    duration: f64,
    /// Sound decoded to see that it works, not handed out yet.
    first: Vec<f32>,
    /// Frames to leave out before the place that was asked for.
    skip: usize,
    breaker: Option<Breaker>,
}
impl Decoder {
    /// `duration` is used if the file doesn't say how long it is.
    pub fn new(mut file: Box<dyn File>, size: Option<u64>, duration: f64, breaker: Option<Breaker>) -> Result<Self, String> {
        let index = Index::read(&mut *file);
        if index.is_none() { file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?; }
        let file: SharedFile = Arc::new(Mutex::new(file));
        // Seekable files are read to their end on opening: don't tell until that is done.
        let seekable = Arc::new(AtomicBool::new(false));
        let head = index.as_ref().map_or_else(|| Arc::from([]), |i| i.head.clone());
        let format = open(View { file: file.clone(), head, at: 0, size, seekable: seekable.clone() })?;
        seekable.store(index.is_none() && size.is_some(), Ordering::Release);
        let known = |t: &&symphonia::core::formats::Track| t.codec_params.codec != CODEC_TYPE_NULL;
        let track = format.default_track().filter(known).or_else(|| format.tracks().iter().find(known)).ok_or("No audio track")?;
        let (id, params) = (track.id, track.codec_params.clone());
        let codec = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(|e| e.to_string())?;
        let stated = params.time_base.zip(params.n_frames).map_or(0., |(base, frames)| seconds(base.calc_time(frames)));
        let mut decoder = Self {
            file, index, format, codec, track: id, time_base: params.time_base,
            channels: params.channels.map_or(2, |c| c.count()), rate: params.sample_rate.unwrap_or(44100),
            duration: if stated > 0. { stated } else { duration }, first: Vec::new(), skip: 0, breaker,
        };
        let mut first = Vec::new();
        if !decoder.next(&mut first)? { return Err("The song has no sound".into()); }
        decoder.first = first;
        Ok(decoder)
    }
    pub fn duration(&self) -> f64 { self.duration }
    /// Decodes until there is some sound; false at the end.
    fn next(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id() != self.track { continue; }
            // Far before the place asked for, decoding would be for nothing. The last packets
            // before it are needed: each one overlaps the next.
            let frames = packet.dur() as usize;
            if self.time_base.is_some_and(|t| t.numer == 1 && t.denom == self.rate) && self.skip > frames + 4096 { self.skip -= frames; continue; }
            let Ok(sound) = self.codec.decode(&packet) else { continue };
            (self.channels, self.rate) = (sound.spec().channels.count(), sound.spec().rate);
            let mut samples = SampleBuffer::<f32>::new(sound.capacity() as u64, *sound.spec());
            samples.copy_interleaved_ref(sound);
            let samples = samples.samples();
            let left_out = self.skip.min(samples.len() / self.channels);
            self.skip -= left_out;
            if left_out * self.channels < samples.len() { out.extend_from_slice(&samples[left_out * self.channels..]); return Ok(true); }
        }
    }
}
impl Decode for Decoder {
    fn channels(&self) -> usize { self.channels }
    fn rate(&self) -> u32 { self.rate }
    fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, String> {
        if !self.first.is_empty() { out.append(&mut self.first); return Ok(true); }
        self.next(out)
    }
    fn seek(&mut self, to: f64) -> Result<(), String> {
        let to = if self.duration > 0. { to.min(self.duration - 0.001) } else { to }.max(0.);
        self.first.clear();
        if let Some(index) = &self.index {
            let (byte, start) = index.find(to);
            self.file.hold().seek(SeekFrom::Start(byte)).map_err(|e| e.to_string())?;
            self.format = open(View { file: self.file.clone(), head: index.head.clone(), at: 0, size: None, seekable: Default::default() })?;
            self.skip = ((to - start) * self.rate as f64).round() as usize;
        } else {
            let time = Time::new(to as u64, to.fract());
            let at = self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) }).map_err(|e| e.to_string())?;
            self.skip = self.time_base.map_or(0, |t| (seconds(t.calc_time(at.required_ts.saturating_sub(at.actual_ts))) * self.rate as f64).round() as usize);
        }
        self.codec.reset();
        Ok(())
    }
    fn breaker(&self) -> Option<Breaker> { self.breaker.clone() }
}
fn seconds(time: Time) -> f64 { time.seconds as f64 + time.frac }
fn open(view: View) -> Result<Box<dyn FormatReader>, String> {
    let mut hint = Hint::new();
    hint.with_extension("m4a");
    let options = FormatOptions { enable_gapless: true, ..Default::default() };
    symphonia::default::get_probe().format(&hint, MediaSourceStream::new(Box::new(view), Default::default()), &options, &MetadataOptions::default()).map(|p| p.format).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::atomic::AtomicU64;
    /// Counts what is read, and how often reading goes on somewhere else: over the network,
    /// each of those is a request.
    #[derive(Clone, Default)]
    struct Meter { bytes: Arc<AtomicU64>, moves: Arc<AtomicU64> }
    struct Metered { file: Cursor<&'static [u8]>, meter: Meter }
    impl Read for Metered { fn read(&mut self, out: &mut [u8]) -> io::Result<usize> { let n = self.file.read(out)?; self.meter.bytes.fetch_add(n as u64, Ordering::Relaxed); Ok(n) } }
    impl Seek for Metered {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            let before = self.file.position();
            let now = self.file.seek(to)?;
            if now != before { self.meter.moves.fetch_add(1, Ordering::Relaxed); }
            Ok(now)
        }
    }
    const WHOLE: &[u8] = include_bytes!("../tests/fixtures/startup-tone.m4a");
    /// Laid out like YouTube's files: pieces of two seconds, and an index of them.
    const PIECES: &[u8] = include_bytes!("../tests/fixtures/pieces.m4a");
    fn decoder(file: &'static [u8], duration: f64) -> (Decoder, Meter) {
        let meter = Meter::default();
        (Decoder::new(Box::new(Metered { file: Cursor::new(file), meter: meter.clone() }), Some(file.len() as u64), duration, None).unwrap(), meter)
    }
    fn take(decoder: &mut Decoder, samples: usize) -> Vec<f32> {
        let mut out = Vec::new();
        while out.len() < samples && decoder.read(&mut out).unwrap() {}
        out.truncate(samples);
        out
    }
    fn same(a: &[f32], b: &[f32]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5) }

    #[test]
    fn starts_without_reading_the_tail_and_preserves_audio() {
        let (mut fast, meter) = decoder(WHOLE, 20.);
        assert!(meter.bytes.load(Ordering::Relaxed) < (WHOLE.len() / 2) as u64, "startup consumed too much of the file");
        let mut normal = rodio::Decoder::builder().with_data(Cursor::new(WHOLE)).with_byte_len(WHOLE.len() as u64).with_hint("m4a").build().unwrap();
        assert!(same(&take(&mut fast, 8192), &normal.by_ref().take(8192).collect::<Vec<_>>()));
        assert_eq!((fast.channels(), fast.rate()), (2, 44100));
        for second in [15, 1] {
            fast.seek(second as f64).unwrap();
            rodio::Source::try_seek(&mut normal, std::time::Duration::from_secs(second)).unwrap();
            assert!(same(&take(&mut fast, 4096), &normal.by_ref().take(4096).collect::<Vec<_>>()), "differs at {second} s");
        }
    }
    #[test]
    fn complete_stream_does_not_stop_early() {
        for (file, seconds) in [(WHOLE, 20), (PIECES, 16)] {
            let count = take(&mut decoder(file, seconds as f64).0, usize::MAX).len();
            assert!(count > 44100 * 2 * (seconds - 1) && count < 44100 * 2 * (seconds + 1), "{count}");
        }
    }
    #[test]
    fn any_place_is_one_request_away_and_exact() {
        let (mut song, meter) = decoder(PIECES, 16.);
        assert_eq!(song.index.as_ref().unwrap().pieces.len(), 8);
        assert_eq!(meter.moves.load(Ordering::Relaxed), 0, "it starts without moving around");
        let all = take(&mut song, usize::MAX);
        for (i, second) in [13.7, 0., 1.99, 2.01, 8.123, 15.9, 5.5].into_iter().enumerate() {
            meter.bytes.store(0, Ordering::Relaxed);
            song.seek(second).unwrap();
            let sound = take(&mut song, 6000);
            assert_eq!(meter.moves.load(Ordering::Relaxed), i as u64 + 1, "one request to get to {second} s");
            assert!(meter.bytes.load(Ordering::Relaxed) < 45_000, "{} bytes read to get to {second} s", meter.bytes.load(Ordering::Relaxed));
            let at = (second * 44100.).round() as usize * 2;
            // Right at the start of a piece the decoder first has to find its footing.
            let sure = if second == 0. { 0 } else { 4096 };
            let there = &all[at + sure..(at + sound.len()).min(all.len())];
            // The decoder fills some bands with noise of its own making, so not to the last bit;
            // but being one sample off would show.
            assert!(there.iter().zip(&sound[sure..]).all(|(a, b)| (a - b).abs() < 1e-3), "wrong sound at {second} s");
        }
        // Beyond the end is the end.
        song.seek(99.).unwrap();
        assert!(take(&mut song, usize::MAX).len() < 44100);
    }
    #[test]
    fn odd_files_have_no_index_instead_of_a_wrong_one() {
        let read = |bytes: Vec<u8>| Index::read(&mut Cursor::new(bytes)).map(|i| i.pieces);
        assert!(read(WHOLE.to_vec()).is_none());
        let sidx = PIECES.windows(4).position(|w| w == b"sidx").unwrap() - 4;
        assert!(read(Vec::new()).is_none() && read(PIECES[..sidx + 90].to_vec()).is_none() && read(vec![0; 64]).is_none());
        let good = read(PIECES.to_vec()).unwrap();
        assert_eq!(good[0].1, 0.);
        assert!(PIECES[good[3].0 as usize + 4..].starts_with(b"moof") && (good[3].1 - 6.).abs() < 0.1, "{good:?}");
        // An index of indexes, and a count that promises more than there is.
        let list = sidx + 8 + if PIECES[sidx + 8] == 1 { 28 } else { 20 };
        for (at, value) in [(list + 4, 0x80u8), (list + 2, 0x7f)] { let mut odd = PIECES.to_vec(); odd[at] |= value; assert!(read(odd).is_none()); }
    }
}
