//! Writes a song's title, artist, album and cover into a saved M4A, in the iTunes layout every
//! player reads (`moov/udta/meta/ilst`), so downloads show properly outside SkewPlay.

#[derive(Default)]
pub struct Tags<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    /// A JPEG; left out when empty.
    pub cover: &'a [u8],
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(body);
    out
}

/// One value: `kind` is 1 for UTF-8 text and 13 for a JPEG.
fn item(name: &[u8; 4], kind: u32, value: &[u8]) -> Vec<u8> {
    if value.is_empty() { return Vec::new(); }
    let mut data = kind.to_be_bytes().to_vec();
    data.extend([0; 4]);
    data.extend(value);
    boxed(name, &boxed(b"data", &data))
}

fn udta(tags: &Tags) -> Vec<u8> {
    let list = [item(b"\xa9nam", 1, tags.title.as_bytes()), item(b"\xa9ART", 1, tags.artist.as_bytes()), item(b"\xa9alb", 1, tags.album.as_bytes()), item(b"covr", 13, tags.cover)].concat();
    let mut meta = vec![0; 4];
    meta.extend(boxed(b"hdlr", b"\0\0\0\0\0\0\0\0mdirappl\0\0\0\0\0\0\0\0\0"));
    meta.extend(boxed(b"ilst", &list));
    boxed(b"udta", &boxed(b"meta", &meta))
}

/// The boxes in `data`: type, start, header length, whole length. `None` if they don't add up.
fn boxes(data: &[u8]) -> Option<Vec<([u8; 4], usize, usize, usize)>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let size = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
        let kind = data.get(at + 4..at + 8)?.try_into().ok()?;
        let (head, size) = match size {
            0 => (8, data.len() - at),
            1 => (16, usize::try_from(u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?)).ok()?),
            _ => (8, size),
        };
        if size < head || size > data.len() - at { return None; }
        found.push((kind, at, head, size));
        at += size;
    }
    Some(found)
}

/// Moves the places `stco`/`co64` tables point at by `by` bytes, for audio stored after `after`.
fn shift_chunks(data: &mut [u8], after: u64, by: i64) -> Option<()> {
    for (kind, at, head, size) in boxes(data)? {
        let body = &mut data[at + head..at + size];
        match &kind {
            b"trak" | b"mdia" | b"minf" | b"stbl" => shift_chunks(body, after, by)?,
            b"stco" | b"co64" => {
                let width = if &kind == b"stco" { 4 } else { 8 };
                let count = u32::from_be_bytes(body.get(4..8)?.try_into().ok()?) as usize;
                for entry in body.get_mut(8..8 + count.checked_mul(width)?)?.chunks_exact_mut(width) {
                    let old = entry.iter().fold(0u64, |n, b| n << 8 | *b as u64);
                    if old < after { continue; }
                    let new = old.checked_add_signed(by)?;
                    if width == 4 { entry.copy_from_slice(&u32::try_from(new).ok()?.to_be_bytes()); } else { entry.copy_from_slice(&new.to_be_bytes()); }
                }
            }
            _ => {}
        }
    }
    Some(())
}

/// Whether a fragment names its audio by its place in the file, which would no longer be right.
fn absolute(moof: &[u8]) -> Option<bool> {
    for (kind, at, head, size) in boxes(moof)? {
        if &kind != b"traf" { continue; }
        let traf = &moof[at + head..at + size];
        for (kind, at, head, _) in boxes(traf)? {
            if &kind == b"tfhd" && traf.get(at + head + 3)? & 1 == 1 { return Some(true); }
        }
    }
    Some(false)
}

/// The same file with `tags` in it, replacing any it had. `None` when the file isn't laid out
/// in a way that can be changed safely; it is fine to keep as it is then.
pub fn tagged(file: &[u8], tags: &Tags) -> Option<Vec<u8>> {
    let top = boxes(file)?;
    let &(_, start, head, size) = top.iter().find(|b| &b.0 == b"moov")?;
    if head != 8 { return None; }
    // An optional index of the fragments' places, at the very end: players do without it.
    let end = match top.last() { Some(&(kind, at, ..)) if &kind == b"mfra" => at, _ => file.len() };
    for (kind, at, head, size) in &top {
        if kind == b"mfra" && *at != end || kind == b"moof" && absolute(&file[at + head..at + size])? { return None; }
    }
    let mut body = Vec::new();
    for (kind, at, _, len) in boxes(&file[start + 8..start + size])? {
        if &kind != b"udta" { body.extend(&file[start + 8 + at..start + 8 + at + len]); }
    }
    let extra = udta(tags);
    let by = (body.len() + extra.len() + 8) as i64 - size as i64;
    shift_chunks(&mut body, (start + size) as u64, by)?;
    body.extend(extra);
    let mut out = Vec::with_capacity(file.len() + by.max(0) as usize);
    out.extend(&file[..start]);
    out.extend(boxed(b"moov", &body));
    out.extend(&file[start + size..end]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broken_files_are_left_alone() {
        let tags = Tags { title: "A", ..Default::default() };
        for bad in [&b""[..], b"not a song", b"\0\0\0\x08moov\0\0\0\x05", &[0xff; 64]] { assert!(tagged(bad, &tags).is_none()); }
        // Fragments that name absolute places can't be moved.
        let moof = boxed(b"moof", &boxed(b"traf", &boxed(b"tfhd", &[0, 0, 0, 1, 0, 0, 0, 1])));
        assert!(tagged(&[boxed(b"moov", b""), moof].concat(), &tags).is_none());
    }
    #[test]
    fn chunk_places_move_with_the_audio_and_old_tags_go() {
        let table = |at: u32| boxed(b"trak", &boxed(b"mdia", &boxed(b"minf", &boxed(b"stbl", &boxed(b"stco", &[&[0; 4][..], &1u32.to_be_bytes(), &at.to_be_bytes()].concat())))));
        let len = (8 + table(0).len()) as u32;
        let file = [boxed(b"moov", &table(len + 8)), boxed(b"mdat", b"AUDIO")].concat();
        let once = tagged(&file, &Tags { title: "First, longer title", ..Default::default() }).unwrap();
        let twice = tagged(&once, &Tags { title: "Two", artist: "B", ..Default::default() }).unwrap();
        for out in [&once, &twice] {
            let at = out.windows(4).position(|w| w == b"stco").unwrap() + 12;
            let place = u32::from_be_bytes(out[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!(&out[place..place + 5], b"AUDIO");
        }
        assert!(!twice.windows(5).any(|w| w == b"First"));
    }
    /// Files made by ffmpeg, read back by ffprobe and by the decoder SkewPlay plays with.
    #[test]
    #[ignore = "needs ffmpeg"]
    fn other_programs_read_the_tags_and_the_audio_is_unchanged() {
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!("skewplay-tags-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cover = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(300, 300, image::Rgb([200, 40, 90]))).write_to(&mut std::io::Cursor::new(&mut cover), image::ImageFormat::Jpeg).unwrap();
        for (name, flags) in [("plain", "+negative_cts_offsets"), ("faststart", "+faststart"), ("dash", "+dash+global_sidx+frag_keyframe+empty_moov+default_base_moof")] {
            let (from, to) = (dir.join(format!("{name}.m4a")), dir.join(format!("{name}-tagged.m4a")));
            assert!(Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=440:duration=8", "-c:a", "aac", "-movflags", flags]).args(if name == "dash" { &["-frag_duration", "2000000"][..] } else { &["-metadata", "title=old"][..] }).arg(&from).status().unwrap().success());
            let out = tagged(&std::fs::read(&from).unwrap(), &Tags { title: "Señorita", artist: "Shawn & Camila", album: "Álbum", cover: &cover }).unwrap_or_else(|| panic!("{name} not tagged"));
            std::fs::write(&to, out).unwrap();
            let probe = Command::new("ffprobe").args(["-v", "error", "-show_entries", "format_tags=title,artist,album:stream=codec_name", "-of", "csv=p=0"]).arg(&to).output().unwrap();
            let said = String::from_utf8_lossy(&probe.stdout).to_string();
            assert!(probe.stderr.is_empty(), "{name}: {}", String::from_utf8_lossy(&probe.stderr));
            for want in ["Señorita", "Shawn & Camila", "Álbum", "mjpeg", "aac"] { assert!(said.contains(want), "{name}: {want} missing in {said}"); }
            let md5 = |p: &std::path::Path| Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(p).args(["-map", "0:a", "-f", "md5", "-"]).output().unwrap().stdout;
            assert_eq!(md5(&from), md5(&to), "{name}: the audio changed");
            crate::native::check_decodes(&to, 7.);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
