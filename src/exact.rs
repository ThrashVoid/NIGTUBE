//! Lossless songs straight to the sound card: at their own rate and with all their bits, past
//! Windows' mixer, which brings everything to one rate. Windows calls that exclusive mode: while
//! it lasts, no other app can be heard on that output.

/// What a song needs of the output.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Want { pub rate: u32, pub bits: u8 }

/// Why an output can't be had that way.
#[derive(Clone, PartialEq, Debug)]
pub enum Refusal {
    /// It may work with the next song.
    Now(String),
    /// Not with songs like this one.
    Never(String),
}
impl Refusal { pub fn says(&self) -> &str { match self { Self::Now(s) | Self::Never(s) => s } } }

/// How samples lie in memory.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { /** 24 bits at the top of 32. */ Wide, Packed, Full, Short }
impl Kind {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub const ALL: [Kind; 4] = [Kind::Wide, Kind::Packed, Kind::Full, Kind::Short];
    /// Bits that carry sound.
    pub fn bits(self) -> u8 { match self { Kind::Wide | Kind::Packed => 24, Kind::Full => 32, Kind::Short => 16 } }
    pub fn bytes(self) -> usize { match self { Kind::Wide | Kind::Full => 4, Kind::Packed => 3, Kind::Short => 2 } }
    /// Writes a sample. Songs of up to 24 bits come out just as they were.
    pub fn put(self, sample: f32, out: &mut [u8]) {
        let whole = |steps: f64| (sample as f64 * steps).round().clamp(-steps, steps - 1.) as i32;
        match self {
            Kind::Wide => out.copy_from_slice(&(whole(8_388_608.) << 8).to_le_bytes()),
            Kind::Packed => out.copy_from_slice(&whole(8_388_608.).to_le_bytes()[..3]),
            Kind::Full => out.copy_from_slice(&whole(2_147_483_648.).to_le_bytes()),
            Kind::Short => out.copy_from_slice(&(whole(32_768.) as i16).to_le_bytes()),
        }
    }
}

#[cfg(windows)]
pub use card::Output;
#[cfg(not(windows))]
pub struct Output { pub want: Want, pub kind: Kind }
#[cfg(not(windows))]
impl Output {
    pub fn open(_: &crate::audio::Device, _: Want, _: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<Self, Refusal> { Err(Refusal::Never("Exact output needs Windows.".into())) }
    pub fn mixer(&self) -> &rodio::mixer::Mixer { unreachable!() }
    pub fn turned(&self) -> f32 { 1. }
}

#[cfg(windows)]
mod card {
    use super::{Kind, Refusal, Want};
    use std::{sync::{atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}, mpsc, Arc}, time::{Duration, Instant}};
    use windows::{core::{GUID, HRESULT}, Win32::{
        Foundation::{CloseHandle, HANDLE, PROPERTYKEY, S_OK, WAIT_OBJECT_0},
        Media::Audio::{eConsole, eRender, Endpoints::IAudioEndpointVolume, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, DEVICE_STATE_ACTIVE, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0},
        System::{Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, StructuredStorage::PropVariantToStringAlloc, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ}, Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, WaitForSingleObject}},
    }};

    const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
    const UNSUPPORTED: HRESULT = HRESULT(0x8889_0008_u32 as i32);
    const IN_USE: HRESULT = HRESULT(0x8889_000A_u32 as i32);
    const NOT_ALLOWED: HRESULT = HRESULT(0x8889_000E_u32 as i32);
    const NOT_ALIGNED: HRESULT = HRESULT(0x8889_0019_u32 as i32);
    /// Sound handed over at a time, in 100 ns: short enough to answer at once, long enough not to
    /// break off on a busy PC.
    const PIECE: i64 = 200_000;
    /// A converter that has just changed its rate takes a moment until it can be heard.
    const WAKE: f64 = 0.2;

    pub struct Output { pub want: Want, pub kind: Kind, mixer: rodio::mixer::Mixer, turned: Arc<AtomicU32>, stop: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>> }
    impl Output {
        /// Takes the output for songs like this. `failed` is set when it is lost later on.
        pub fn open(device: &crate::audio::Device, want: Want, failed: Arc<AtomicBool>) -> Result<Self, Refusal> {
            let (mixer, sound) = rodio::mixer::mixer(2, want.rate);
            let (stop, turned) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(1f32.to_bits())));
            let (tell, told) = mpsc::sync_channel(1);
            let (device, ends, gain) = (device.clone(), stop.clone(), turned.clone());
            let thread = std::thread::Builder::new().name("exact output".into()).spawn(move || {
                let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let done = unsafe { run(&device, want, sound, &ends, &gain, &tell) };
                if com.is_ok() { unsafe { CoUninitialize() }; }
                match done {
                    Ok(()) => {}
                    Err(why) => { let _ = tell.try_send(Err(why)); if !ends.load(Relaxed) { failed.store(true, Relaxed); } }
                }
            }).map_err(|e| Refusal::Now(e.to_string()))?;
            match told.recv_timeout(Duration::from_secs(5)) {
                Ok(Ok(kind)) => Ok(Self { want, kind, mixer, turned, stop, thread: Some(thread) }),
                Ok(Err(why)) => { let _ = thread.join(); Err(why) }
                Err(_) => { stop.store(true, Relaxed); Err(Refusal::Never("This output doesn't answer in exact mode.".into())) }
            }
        }
        pub fn mixer(&self) -> &rodio::mixer::Mixer { &self.mixer }
        /// What is left of the sound after Windows' volume, where that has to be applied here.
        pub fn turned(&self) -> f32 { f32::from_bits(self.turned.load(Relaxed)) }
    }
    impl Drop for Output {
        /// The output is free for others once this returns.
        fn drop(&mut self) {
            self.stop.store(true, Relaxed);
            if let Some(thread) = self.thread.take() { let _ = thread.join(); }
        }
    }

    unsafe fn name(device: &IMMDevice) -> windows::core::Result<String> {
        let text = PropVariantToStringAlloc(&device.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)?)?;
        let name = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as _));
        Ok(name)
    }
    /// The same device as the one on the list, whose id is made of its name and its number among those of that name.
    unsafe fn find(wanted: &crate::audio::Device) -> windows::core::Result<Option<IMMDevice>> {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        if wanted.is_default { return all.GetDefaultAudioEndpoint(eRender, eConsole).map(Some); }
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut counts = std::collections::HashMap::new();
        for i in 0..list.GetCount()? {
            let device = list.Item(i)?;
            let Ok(name) = name(&device) else { continue };
            let count = counts.entry(name.clone()).or_insert(0usize);
            *count += 1;
            if format!("{}:{}:{}", name.len(), name, *count) == wanted.id { return Ok(Some(device)); }
        }
        Ok(None)
    }
    fn format(kind: Kind, rate: u32) -> WAVEFORMATEXTENSIBLE {
        let (bits, align) = (kind.bytes() as u16 * 8, kind.bytes() as u16 * 2);
        WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX { wFormatTag: 0xFFFE, nChannels: 2, nSamplesPerSec: rate, nAvgBytesPerSec: rate * align as u32, nBlockAlign: align, wBitsPerSample: bits, cbSize: 22 },
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: kind.bits() as u16 },
            dwChannelMask: 3,
            SubFormat: PCM,
        }
    }
    struct Event(HANDLE);
    impl Drop for Event { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

    fn lost(e: windows::core::Error) -> Refusal {
        match e.code() {
            IN_USE => Refusal::Now("Another app has this output to itself right now.".into()),
            NOT_ALLOWED => Refusal::Never("Windows doesn't let apps have this output to themselves. That is switched on in Windows' sound settings, in the output's advanced properties.".into()),
            _ => Refusal::Now(format!("This output can't play exactly right now ({}).", e.message().trim().trim_end_matches('.'))),
        }
    }
    /// Records from a device that has this in its name, past Windows' mixer as well.
    #[cfg(test)]
    pub unsafe fn record(part: &str, rate: u32, secs: f32) -> windows::core::Result<Vec<i32>> {
        use windows::Win32::Media::Audio::{eCapture, IAudioCaptureClient};
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = all.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let device = (0..list.GetCount()?).filter_map(|i| list.Item(i).ok()).find(|d| name(d).is_ok_and(|n| n.contains(part))).expect("the other end");
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let kind = Kind::ALL.into_iter().find(|k| k.bits() >= 24 && client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, &format(*k, rate).Format, None) == S_OK).expect("records 24 bits");
        client.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, 0, 1_000_000, 0, &format(kind, rate).Format, None)?;
        let sound: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let (mut heard, began) = (Vec::new(), Instant::now());
        while began.elapsed().as_secs_f32() < secs {
            std::thread::sleep(Duration::from_millis(3));
            while sound.GetNextPacketSize()? > 0 {
                let (mut at, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                sound.GetBuffer(&mut at, &mut frames, &mut flags, None, None)?;
                for b in std::slice::from_raw_parts(at, frames as usize * 2 * kind.bytes()).chunks_exact(kind.bytes()) {
                    heard.push(if kind == Kind::Packed { i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8 } else { i32::from_le_bytes([b[0], b[1], b[2], b[3]]) >> 8 });
                }
                sound.ReleaseBuffer(frames)?;
            }
        }
        client.Stop()?;
        println!("recorded as {kind:?}");
        Ok(heard)
    }
    unsafe fn run(device: &crate::audio::Device, want: Want, mut sound: rodio::mixer::MixerSource, stop: &AtomicBool, turned: &AtomicU32, tell: &mpsc::SyncSender<Result<Kind, Refusal>>) -> Result<(), Refusal> {
        let device = find(device).map_err(lost)?.ok_or_else(|| Refusal::Now("This output is gone.".into()))?;
        let mut client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(lost)?;
        let mut kind = None;
        for try_ in Kind::ALL.into_iter().filter(|k| k.bits() >= want.bits) {
            match client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, &format(try_, want.rate).Format, None) {
                S_OK => { kind = Some(try_); break; }
                e if e == UNSUPPORTED || e.is_ok() => {}
                e if e == NOT_ALLOWED || e == IN_USE => return Err(lost(e.into())),
                // Drivers answer all sorts of things to what they don't know.
                _ => {}
            }
        }
        let Some(kind) = kind else { return Err(Refusal::Never(format!("This output doesn't take {}-bit sound at {} kHz.", want.bits, want.rate as f32 / 1000.))) };
        let format = format(kind, want.rate);
        let mut shortest = 0;
        client.GetDevicePeriod(None, Some(&mut shortest)).map_err(lost)?;
        let mut piece = PIECE.max(shortest);
        let mut again = false;
        loop {
            match client.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, piece, piece, &format.Format, None) {
                Ok(()) => break,
                // The card says which length suits it.
                Err(e) if e.code() == NOT_ALIGNED && !again => {
                    let frames = client.GetBufferSize().map_err(lost)?;
                    piece = (10_000_000. * frames as f64 / want.rate as f64 + 0.5) as i64;
                    client = device.Activate(CLSCTX_ALL, None).map_err(lost)?;
                    again = true;
                }
                Err(e) => return Err(lost(e)),
            }
        }
        let event = Event(CreateEventW(None, false, false, None).map_err(lost)?);
        client.SetEventHandle(event.0).map_err(lost)?;
        let frames = client.GetBufferSize().map_err(lost)?;
        let out: IAudioRenderClient = client.GetService().map_err(lost)?;
        // Past Windows' mixer its volume only counts if the card applies it itself. Otherwise it
        // is applied here, so that the volume keys work and nothing is suddenly loud.
        let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok();
        let does = volume.as_ref().and_then(|v| v.QueryHardwareSupport().ok()).unwrap_or(0);
        let level = || -> f32 {
            let Some(v) = &volume else { return 1. };
            if does & 2 == 0 && v.GetMute().is_ok_and(|m| m.as_bool()) { return 0. }
            if does & 1 != 0 { return 1. }
            v.GetMasterVolumeLevel().map_or(1., |db| if db >= 0. { 1. } else { 10f32.powf(db / 20.) })
        };
        let mut gain = level();
        turned.store(gain.to_bits(), Relaxed);
        let silence = |frames: u32| -> windows::core::Result<()> { out.GetBuffer(frames)?; out.ReleaseBuffer(frames, 2) };
        silence(frames).map_err(lost)?;
        let mut task = 0;
        let fast = AvSetMmThreadCharacteristicsW(windows::core::w!("Pro Audio"), &mut task).ok();
        client.Start().map_err(lost)?;
        let (mut begun, mut looked, mut wake) = (false, Instant::now(), (WAKE * want.rate as f64) as i64);
        let result = loop {
            if stop.load(Relaxed) { break Ok(()); }
            if WaitForSingleObject(event.0, 1500) != WAIT_OBJECT_0 { break Err(Refusal::Never("This output doesn't ask for sound in exact mode.".into())); }
            if !begun { begun = true; let _ = tell.try_send(Ok(kind)); }
            if wake > 0 { wake -= frames as i64; if let Err(e) = silence(frames) { break Err(lost(e)); } continue; }
            if looked.elapsed() > Duration::from_millis(80) { looked = Instant::now(); turned.store(level().to_bits(), Relaxed); }
            let to = f32::from_bits(turned.load(Relaxed));
            let room = match out.GetBuffer(frames) { Ok(p) => std::slice::from_raw_parts_mut(p, frames as usize * 2 * kind.bytes()), Err(e) => break Err(lost(e)) };
            let step = (to - gain) / frames as f32;
            for (i, frame) in room.chunks_exact_mut(2 * kind.bytes()).enumerate() {
                let g = if step == 0. { gain } else { gain + step * i as f32 };
                for place in frame.chunks_exact_mut(kind.bytes()) { kind.put(sound.next().unwrap_or(0.) * g, place); }
            }
            gain = to;
            if let Err(e) = out.ReleaseBuffer(frames, 0) { break Err(lost(e)); }
        };
        let _ = client.Stop();
        if let Some(fast) = fast { let _ = AvRevertMmThreadCharacteristics(fast); }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// What tests/fixtures/exact.* hold: noise that uses all 24 bits, at 96 kHz.
    fn written() -> Vec<i32> {
        let mut x = 0x2545_F491u32;
        let mut all: Vec<i32> = (0..2 * 9600).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; (x >> 8) as i32 - (1 << 23) }).collect();
        all[..4].copy_from_slice(&[8_388_607, -8_388_608, 1, -1]);
        all
    }
    fn back(kind: Kind, b: &[u8]) -> i32 { match kind {
        Kind::Wide | Kind::Full => i32::from_le_bytes(b.try_into().unwrap()) >> 8,
        Kind::Packed => i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8,
        Kind::Short => (i16::from_le_bytes(b.try_into().unwrap()) as i32) << 8,
    } }
    #[test]
    fn every_24_bit_sample_comes_out_as_it_was() {
        for value in (-(1 << 23)..1 << 23).step_by(7).chain([-(1 << 23), -1, 0, 1, (1 << 23) - 1]) {
            for kind in [Kind::Wide, Kind::Packed, Kind::Full] {
                let mut b = [0; 4];
                kind.put(value as f32 / 8_388_608., &mut b[..kind.bytes()]);
                assert_eq!(back(kind, &b[..kind.bytes()]), value, "{kind:?}");
            }
        }
        for value in i16::MIN..=i16::MAX { let mut b = [0; 2]; Kind::Short.put(value as f32 / 32768., &mut b); assert_eq!(i16::from_le_bytes(b), value); }
        let mut b = [0; 4];
        Kind::Wide.put(1.5, &mut b); assert_eq!(back(Kind::Wide, &b), 8_388_607);
        Kind::Wide.put(f32::NAN, &mut b); assert_eq!(back(Kind::Wide, &b), 0);
    }
    /// From the file through everything a song passes on its way, to what the sound card is given.
    #[test]
    fn a_lossless_file_reaches_the_sound_card_bit_for_bit() {
        for name in ["exact.flac", "exact-alac.m4a", "exact.wav"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name);
            let quality = crate::quality::of(&path).unwrap();
            assert!(quality.lossless && (quality.bits, quality.rate) == (24, 96_000), "{quality:?}");
            let (mixer, sound) = rodio::mixer::mixer(2, 96_000);
            let _sink = crate::native::sound_to(&mixer, &path, 96_000);
            let mut heard = Vec::new();
            let began = std::time::Instant::now();
            for s in sound_or_silence(sound) {
                let mut b = [0; 4]; Kind::Wide.put(s, &mut b);
                let v = back(Kind::Wide, &b);
                if heard.is_empty() && v == 0 { assert!(began.elapsed().as_secs() < 5, "silent"); std::thread::yield_now(); continue; }
                heard.push(v);
                if heard.len() == 2 * 9600 { break; }
            }
            let written = written();
            // Sound that wasn't ready yet when it was asked for comes in softly, over 256 frames.
            let wrong = heard.iter().zip(&written).rposition(|(a, b)| a != b).map_or(0, |at| at + 1);
            assert!(wrong <= 512, "{name}: different up to {wrong}");
        }
    }
    fn sound_or_silence(mut sound: rodio::mixer::MixerSource) -> impl Iterator<Item = f32> { std::iter::from_fn(move || Some(sound.next().unwrap_or(0.))) }

    /// Plays the noise straight to a virtual sound card and compares what comes out at its other end.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a virtual sound card, see .github/workflows/sound.yml"]
    fn the_sound_card_gets_every_bit() {
        let info = crate::audio::Device { is_default: true, ..Default::default() };
        for rate in [44_100, 48_000, 88_200, 96_000, 192_000] { for bits in [16, 24] {
            let began = std::time::Instant::now();
            match Output::open(&info, Want { rate, bits }, Default::default()) { Ok(o) => println!("{rate} Hz, {bits} bits: {:?}, open after {:?}, Windows' volume leaves {}", o.kind, began.elapsed(), o.turned()), Err(e) => println!("{rate} Hz, {bits} bits: {e:?}") }
        } }
        let rate = 48_000;
        let output = Output::open(&info, Want { rate, bits: 24 }, Default::default()).unwrap();
        assert!(crate::native::takes(&info).is_err(), "two have it at once");
        let listener = std::thread::spawn(move || unsafe { card::record("CABLE Output", rate, 1.5) }.unwrap());
        std::thread::sleep(std::time::Duration::from_millis(600));
        let noise = written();
        output.mixer().add(rodio::buffer::SamplesBuffer::new(2, rate, noise.iter().map(|v| *v as f32 / 8_388_608.).collect::<Vec<_>>()));
        let heard = listener.join().unwrap();
        // Where it begins: the best fit of a few frames from the middle.
        let probe = &noise[4000..4040];
        let fit = |at: usize| probe.iter().zip(&heard[at..]).map(|(a, b)| (a - b).unsigned_abs() as u64).sum::<u64>();
        let at = (0..heard.len().saturating_sub(40)).step_by(2).min_by_key(|at| fit(*at)).expect("nothing heard");
        let from = at.checked_sub(4000).expect("begins too early");
        let apart = noise.iter().zip(&heard[from..]).map(|(a, b)| a.abs_diff(*b)).collect::<Vec<_>>();
        println!("{} samples, {} differ, by {} at most", apart.len(), apart.iter().filter(|d| **d > 0).count(), apart.iter().max().unwrap());
        for i in [4000, 4001, 4002, 4003, 4004, 4005] { println!("{} came as {}", noise[i], heard[from + i]); }
        // The cable itself carries 19 bits and cuts off the rest. All that it carries has to be right.
        assert!(apart.len() == noise.len() && noise.iter().zip(&heard[from..]).all(|(a, b)| a >> 5 == b >> 5));
        drop(output);
        crate::native::takes(&info).expect("free again");
    }
}
