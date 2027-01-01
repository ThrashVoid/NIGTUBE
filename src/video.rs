//! Makes MP4 films (H.264 and AAC) from pictures and sound, with what Windows has for it: Media
//! Foundation. Its libraries are opened only when a film is made, because the N editions of
//! Windows come without them and SkewPlay has to start there too.
//!
//! On other systems, where SkewPlay is only developed, `ffmpeg` does the same work.
//!
//! A film is made on one thread of its own: open it, give it every picture in order, finish it.
//! Until then it has another name, so that a film which was given up leaves nothing behind.
use std::path::{Path, PathBuf};

/// The sound's samples a second.
pub const RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// In pixels; both have to be even.
    pub size: [u32; 2],
    /// Pictures a second.
    pub pace: u32,
}

pub struct Film {
    maker: Option<maker::Maker>,
    shape: Shape,
    /// Left and right in turn, at `RATE`, for the whole film. Empty for a silent one.
    sound: Vec<f32>,
    pictures: u64,
    packed: Vec<u8>,
    part: PathBuf,
    to: PathBuf,
}

impl Film {
    /// `to` ends in ".mp4". A file that is already there is replaced once the film is finished.
    pub fn create(to: &Path, shape: Shape, sound: Vec<f32>) -> Result<Self, String> {
        let [w, h] = shape.size;
        if w == 0 || h == 0 || w % 2 + h % 2 > 0 || shape.pace == 0 { return Err("A film needs an even width and height".into()); }
        if let Some(folder) = to.parent() { std::fs::create_dir_all(folder).map_err(|e| format!("Couldn't make the folder for the video: {e}"))?; }
        let part = to.with_extension("part.mp4");
        let _ = std::fs::remove_file(&part);
        let maker = maker::Maker::create(&part, shape, &sound)?;
        Ok(Self { maker: Some(maker), shape, sound, pictures: 0, packed: Vec::new(), part, to: to.to_owned() })
    }
    /// Adds the next picture: red, green, blue and opacity (which is ignored), from the top left.
    pub fn picture(&mut self, rgba: &[u8]) -> Result<(), String> {
        let [w, h] = self.shape.size.map(|s| s as usize);
        if rgba.len() != w * h * 4 { return Err("A picture of the wrong size".into()); }
        pack(rgba, w, h, &mut self.packed);
        let Some(maker) = &mut self.maker else { return Err("The film is finished".into()) };
        // Sound and pictures go in side by side; an encoder waits for the one that is behind.
        let at = |n: u64| ((n * RATE as u64 / self.shape.pace as u64) as usize * 2).min(self.sound.len());
        let sound = &self.sound[at(self.pictures)..at(self.pictures + 1)];
        if !sound.is_empty() { maker.sound(sound, at(self.pictures) as u64 / 2)?; }
        maker.picture(&self.packed, self.pictures)?;
        self.pictures += 1;
        Ok(())
    }
    pub fn finish(mut self) -> Result<(), String> {
        if let Some(maker) = self.maker.take() { maker.finish()?; }
        crate::store::replace(&self.part, &self.to).map_err(|e| format!("Couldn't save the video: {e}"))
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        // The file is closed first.
        self.maker = None;
        let _ = std::fs::remove_file(&self.part);
    }
}

/// Packs a picture the way encoders take it (NV12): the brightness of every pixel, then the
/// colour of every four, in the numbers that HD video uses (BT.709, 16 to 235).
fn pack(rgba: &[u8], w: usize, h: usize, out: &mut Vec<u8>) {
    out.resize(w * h * 3 / 2, 0);
    let (light, colour) = out.split_at_mut(w * h);
    for (from, to) in rgba.chunks_exact(4).zip(light) {
        let (r, g, b) = (from[0] as i32, from[1] as i32, from[2] as i32);
        *to = ((11966 * r + 40254 * g + 4064 * b + (16 << 16) + 32768) >> 16) as u8;
    }
    for (y, row) in colour.chunks_exact_mut(w).enumerate() {
        let (above, below) = (&rgba[2 * y * w * 4..][..w * 4], &rgba[(2 * y + 1) * w * 4..][..w * 4]);
        for ((to, a), b) in row.chunks_exact_mut(2).zip(above.chunks_exact(8)).zip(below.chunks_exact(8)) {
            let sum = |c: usize| a[c] as i32 + a[c + 4] as i32 + b[c] as i32 + b[c + 4] as i32;
            let (r, g, b) = (sum(0), sum(1), sum(2));
            to[0] = ((-6596 * r - 22189 * g + 28784 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
            to[1] = ((28784 * r - 26145 * g - 2639 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
        }
    }
}
/// How much a second of film may weigh, in bits: enough that text keeps its edges.
fn weight(shape: Shape) -> u32 { (shape.size[0] as f64 * shape.size[1] as f64 * shape.pace as f64 * 0.16).clamp(1.5e6, 4e7) as u32 }
fn whole(sound: &[f32]) -> Vec<u8> { sound.iter().flat_map(|s| ((s.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes()).collect() }

#[cfg(windows)]
mod maker {
    use super::{weight, whole, Shape, RATE};
    use std::{ffi::c_void, path::Path, sync::OnceLock};
    use windows::core::{s, w, Interface, GUID, HRESULT, HSTRING, PCSTR, PCWSTR};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    type New = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
    /// What is used of Media Foundation's libraries.
    struct Calls {
        start: unsafe extern "system" fn(u32, u32) -> HRESULT,
        stop: unsafe extern "system" fn() -> HRESULT,
        kind: New,
        sample: New,
        buffer: unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT,
        writer: unsafe extern "system" fn(PCWSTR, *mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
    }
    fn calls() -> Option<&'static Calls> {
        static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
        CALLS.get_or_init(|| unsafe {
            let platform = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let writing = LoadLibraryExW(w!("mfreadwrite.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let find = |name: PCSTR| GetProcAddress(platform, name);
            // Their shapes are those that Microsoft documents.
            Some(Calls {
                start: std::mem::transmute(find(s!("MFStartup"))?),
                stop: std::mem::transmute(find(s!("MFShutdown"))?),
                kind: std::mem::transmute(find(s!("MFCreateMediaType"))?),
                sample: std::mem::transmute(find(s!("MFCreateSample"))?),
                buffer: std::mem::transmute(find(s!("MFCreateMemoryBuffer"))?),
                writer: std::mem::transmute(GetProcAddress(writing, s!("MFCreateSinkWriterFromURL"))?),
            })
        }).as_ref()
    }
    const MISSING: &str = "Windows' video parts are missing. On an N edition of Windows, install the Media Feature Pack under Settings, Optional features.";

    fn made<T: Interface>(make: impl FnOnce(*mut *mut c_void) -> HRESULT) -> windows::core::Result<T> {
        let mut new = std::ptr::null_mut();
        make(&mut new).ok()?;
        // It is owned by whoever asked for it.
        unsafe { Ok(T::from_raw(new)) }
    }

    /// COM and Media Foundation, for as long as this thread needs them.
    struct Running(&'static Calls, bool);
    impl Running {
        fn start() -> Result<Self, String> {
            let calls = calls().ok_or(MISSING)?;
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let running = unsafe { (calls.start)(MF_VERSION, MFSTARTUP_LITE) };
            if running.is_err() { if com { unsafe { CoUninitialize(); } } return Err(MISSING.into()); }
            Ok(Self(calls, com))
        }
    }
    impl Drop for Running { fn drop(&mut self) { unsafe { let _ = (self.0.stop)(); if self.1 { CoUninitialize(); } } } }

    pub struct Maker { writer: IMFSinkWriter, shape: Shape, pictures: u32, sounds: u32, /** Last, so that it goes last. */ running: Running }
    impl Maker {
        pub fn create(to: &Path, shape: Shape, sound: &[f32]) -> Result<Self, String> {
            let running = Running::start()?;
            let (writer, pictures, sounds) = unsafe { Self::open(running.0, to, shape, !sound.is_empty()) }.map_err(|e| format!("Windows couldn't start the video: {}", e.message()))?;
            Ok(Self { writer, shape, pictures, sounds, running })
        }
        unsafe fn open(calls: &Calls, to: &Path, shape: Shape, sounds: bool) -> windows::core::Result<(IMFSinkWriter, u32, u32)> { unsafe {
            let writer: IMFSinkWriter = made(|new| (calls.writer)(PCWSTR(HSTRING::from(to.as_os_str()).as_ptr()), std::ptr::null_mut(), std::ptr::null_mut(), new))?;
            let video = |kind: &GUID| -> windows::core::Result<IMFMediaType> {
                let t: IMFMediaType = made(|new| (calls.kind)(new))?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, kind)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, (shape.size[0] as u64) << 32 | shape.size[1] as u64)?;
                t.SetUINT64(&MF_MT_FRAME_RATE, (shape.pace as u64) << 32 | 1)?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                // Said in the file, so that players show the colours as they were.
                t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
                Ok(t)
            };
            let out = video(&MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, weight(shape))?;
            out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let pictures = writer.AddStream(&out)?;
            writer.SetInputMediaType(pictures, &video(&MFVideoFormat_NV12)?, None)?;
            let mut stream = 0;
            if sounds {
                let audio = |kind: &GUID, second: u32| -> windows::core::Result<IMFMediaType> {
                    let t: IMFMediaType = made(|new| (calls.kind)(new))?;
                    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                    t.SetGUID(&MF_MT_SUBTYPE, kind)?;
                    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
                    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                    t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, second)?;
                    Ok(t)
                };
                // 192 kbit/s, the most that Windows' encoder makes.
                stream = writer.AddStream(&audio(&MFAudioFormat_AAC, 24_000)?)?;
                let plain = audio(&MFAudioFormat_PCM, RATE * 4)?;
                plain.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                writer.SetInputMediaType(stream, &plain, None)?;
            }
            writer.BeginWriting()?;
            Ok((writer, pictures, stream))
        } }
        /// Times are in units of 100 nanoseconds.
        fn write(&self, stream: u32, bytes: &[u8], from: u64, to: u64) -> Result<(), String> {
            let calls = self.running.0;
            (|| unsafe {
                let buffer: IMFMediaBuffer = made(|new| (calls.buffer)(bytes.len() as u32, new))?;
                let mut data = std::ptr::null_mut();
                buffer.Lock(&mut data, None, None)?;
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(bytes.len() as u32)?;
                let sample: IMFSample = made(|new| (calls.sample)(new))?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(from as i64)?;
                sample.SetSampleDuration((to - from) as i64)?;
                self.writer.WriteSample(stream, &sample)
            })().map_err(|e: windows::core::Error| format!("Windows couldn't make the video: {}", e.message()))
        }
        pub fn picture(&mut self, packed: &[u8], n: u64) -> Result<(), String> {
            let at = |n: u64| n * 10_000_000 / self.shape.pace as u64;
            self.write(self.pictures, packed, at(n), at(n + 1))
        }
        pub fn sound(&mut self, sound: &[f32], from: u64) -> Result<(), String> {
            let at = |n: u64| n * 10_000_000 / RATE as u64;
            self.write(self.sounds, &whole(sound), at(from), at(from + sound.len() as u64 / 2))
        }
        pub fn finish(self) -> Result<(), String> { unsafe { self.writer.Finalize() }.map_err(|e| format!("Windows couldn't finish the video: {}", e.message())) }
    }
}

#[cfg(not(windows))]
mod maker {
    use super::{weight, whole, Shape, RATE};
    use std::{io::Write, path::{Path, PathBuf}, process::{Child, Command, Stdio}};

    pub struct Maker { child: Child, sound: Option<PathBuf> }
    impl Maker {
        pub fn create(to: &Path, shape: Shape, sound: &[f32]) -> Result<Self, String> {
            let mut command = Command::new("ffmpeg");
            command.args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"])
                .args(["-s", &format!("{}x{}", shape.size[0], shape.size[1]), "-r", &shape.pace.to_string(), "-i", "-"]);
            let file = (!sound.is_empty()).then(|| to.with_extension("pcm"));
            if let Some(file) = &file {
                std::fs::write(file, whole(sound)).map_err(|e| e.to_string())?;
                command.args(["-f", "s16le", "-ar", &RATE.to_string(), "-ac", "2", "-i"]).arg(file).args(["-c:a", "aac", "-b:a", "192k", "-shortest"]);
            }
            let child = command.args(["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-b:v", &weight(shape).to_string()]).arg(to).stdin(Stdio::piped()).spawn().map_err(|e| format!("No ffmpeg: {e}"))?;
            Ok(Self { child, sound: file })
        }
        pub fn picture(&mut self, packed: &[u8], _n: u64) -> Result<(), String> { self.child.stdin.as_mut().ok_or("closed")?.write_all(packed).map_err(|e| e.to_string()) }
        pub fn sound(&mut self, _sound: &[f32], _from: u64) -> Result<(), String> { Ok(()) }
        pub fn finish(mut self) -> Result<(), String> {
            drop(self.child.stdin.take());
            if self.child.wait().map_err(|e| e.to_string())?.success() { Ok(()) } else { Err("ffmpeg failed".into()) }
        }
    }
    impl Drop for Maker { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); if let Some(file) = &self.sound { let _ = std::fs::remove_file(file); } } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_are_packed_as_hd_video_has_them() {
        // What BT.709 says of white, black, red, green and blue.
        for (rgb, yuv) in [([255, 255, 255], [235, 128, 128]), ([0, 0, 0], [16, 128, 128]), ([255, 0, 0], [63, 102, 240]), ([0, 255, 0], [173, 42, 26]), ([0, 0, 255], [32, 240, 118])] {
            let rgba: Vec<u8> = std::iter::repeat_n([rgb[0], rgb[1], rgb[2], 255], 8).flatten().collect();
            let mut out = Vec::new();
            pack(&rgba, 4, 2, &mut out);
            let near = |a: u8, b: i32| (a as i32 - b).abs() <= 1;
            assert!(out.len() == 12 && out[..8].iter().all(|y| near(*y, yuv[0])) && near(out[8], yuv[1]) && near(out[9], yuv[2]), "{rgb:?}: {out:?}");
        }
    }
    /// A second of film with a tone. Where there is a decoder in reach it is looked at again by
    /// hand: its path is in SKEWPLAY_TEST_FILM.
    #[test]
    #[ignore = "needs Windows' Media Foundation, or ffmpeg"]
    fn makes_a_film_with_sound() {
        let to = std::env::var_os("SKEWPLAY_TEST_FILM").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("skewplay-film.mp4"));
        let shape = Shape { size: [1080, 1920], pace: 30 };
        let sound = (0..RATE * 2).flat_map(|i| { let s = (i as f32 / RATE as f32 * 440. * std::f32::consts::TAU).sin() * 0.3; [s, s] }).collect();
        let started = std::time::Instant::now();
        let mut film = Film::create(&to, shape, sound).unwrap();
        for n in 0..60usize {
            // Red above, blue below, and a white block that goes down.
            let rgba: Vec<u8> = (0..1920usize).flat_map(|y| (0..1080usize).flat_map(move |x| if (400..680).contains(&x) && (n * 20..n * 20 + 280).contains(&y) { [255, 255, 255, 255] } else if y < 960 { [220, 30, 40, 255] } else { [20, 60, 220, 255] })).collect();
            film.picture(&rgba).unwrap();
        }
        film.finish().unwrap();
        println!("two seconds of film in {:?}, {} KB", started.elapsed(), std::fs::metadata(&to).unwrap().len() / 1024);
        assert!(!to.with_extension("part.mp4").exists());
        // One that is given up leaves nothing.
        let other = to.with_file_name("skewplay-given-up.mp4");
        let mut film = Film::create(&other, Shape { size: [64, 64], pace: 30 }, Vec::new()).unwrap();
        film.picture(&[9; 64 * 64 * 4]).unwrap();
        drop(film);
        assert!(!other.exists() && !other.with_extension("part.mp4").exists());
    }
}
