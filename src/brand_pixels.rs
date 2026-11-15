// Shared by the executable resource and runtime window icon.
pub fn rgba(size: usize) -> Vec<u8> {
    let mut pixels = vec![0; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0_f32; 4];
            for sy in 0..3 {
                for sx in 0..3 {
                    let p = [(x as f32 + (sx as f32 + 0.5) / 3.) / size as f32,
                             (y as f32 + (sy as f32 + 0.5) / 3.) / size as f32];
                    let radius = (p[0] - 0.5).hypot(p[1] - 0.5);
                    if radius > 0.465 { continue; }
                    let mut rgb = if radius > 0.46 { [42.; 3] } else { [18.; 3] };
                    for (cx, half) in [(0.33_f32, 0.245_f32), (0.50, 0.175), (0.67, 0.105)] {
                        let nearest_y = p[1].clamp(0.5 - half + 0.052, 0.5 + half - 0.052);
                        if (p[0] - cx).hypot(p[1] - nearest_y) <= 0.052 { rgb = [250.; 3]; }
                    }
                    for i in 0..3 { sum[i] += rgb[i]; }
                    sum[3] += 255.;
                }
            }
            let i = (y * size + x) * 4;
            if sum[3] > 0. {
                for c in 0..3 { pixels[i + c] = (sum[c] * 255. / sum[3]).round() as u8; }
                pixels[i + 3] = (sum[3] / 9.).round() as u8;
            }
        }
    }
    pixels
}

#[allow(dead_code)]
pub fn ico() -> Vec<u8> {
    let sizes = [16_usize, 24, 32, 48, 64, 128, 256];
    let mut result = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut payload = Vec::new();
    for size in sizes {
        let rgba = rgba(size);
        let mask_stride = ((size + 31) / 32) * 4;
        let length = 40 + size * size * 4 + mask_stride * size;
        result.extend_from_slice(&[if size == 256 {0} else {size as u8}, if size == 256 {0} else {size as u8}, 0, 0, 1, 0, 32, 0]);
        result.extend_from_slice(&(length as u32).to_le_bytes());
        result.extend_from_slice(&((6 + 16 * sizes.len() + payload.len()) as u32).to_le_bytes());
        payload.extend_from_slice(&40_u32.to_le_bytes());
        payload.extend_from_slice(&(size as i32).to_le_bytes());
        payload.extend_from_slice(&((size * 2) as i32).to_le_bytes());
        payload.extend_from_slice(&[1, 0, 32, 0]);
        payload.extend_from_slice(&[0; 24]);
        for y in (0..size).rev() {
            for x in 0..size {
                let i = (y * size + x) * 4;
                payload.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
            }
        }
        payload.resize(payload.len() + mask_stride * size, 0);
    }
    result.extend_from_slice(&payload);
    result
}
