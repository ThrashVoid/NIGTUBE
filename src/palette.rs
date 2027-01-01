//! Cover-art palette extraction, excluding neutral letterboxing and highlights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub primary: [f32; 3],
    pub secondary: [f32; 3],
    /// A further colour that is unlike both, where there is one.
    pub third: Option<[f32; 3]>,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            primary: [0.46, 0.16, 0.92],
            secondary: [0.20, 0.07, 0.43],
            third: None,
        }
    }
}
fn hue(rgb: [f32; 3]) -> (f32, f32, f32) {
    let max = rgb.into_iter().fold(0., f32::max);
    let min = rgb.into_iter().fold(1., f32::min);
    let d = max - min;
    let h = if d < 0.00001 {
        0.
    } else if max == rgb[0] {
        ((rgb[1] - rgb[2]) / d).rem_euclid(6.)
    } else if max == rgb[1] {
        (rgb[2] - rgb[0]) / d + 2.
    } else {
        (rgb[0] - rgb[1]) / d + 4.
    };
    (h / 6., if max > 0. { d / max } else { 0. }, max)
}
fn tone(mut color: [f32; 3]) -> [f32; 3] {
    let max = color.into_iter().fold(0., f32::max).max(0.01);
    let v = max.clamp(0.55, 0.88);
    for c in &mut color {
        *c = (*c / max * v).clamp(0.025, 0.95);
    }
    color
}
impl Palette {
    pub fn from_image(image: &image::DynamicImage) -> Self {
        let pixels = image.thumbnail(64, 64).to_rgb8();
        let mut sums = [[0.; 3]; 24];
        let mut weights = [0.; 24];
        for p in pixels.pixels() {
            let rgb = p.0.map(|v| v as f32 / 255.);
            let (h, s, v) = hue(rgb);
            if s < 0.18 || v < 0.09 || (v > 0.96 && s < 0.3) {
                continue;
            }
            let i = ((h * 24.) as usize).min(23);
            // Faces are on many covers, but they aren't what gives one its colour.
            let skin = (0.01..0.12).contains(&h) && s < 0.62 && v > 0.3;
            let w = s * s * (0.25 + 0.75 * v) * if skin { 0.25 } else { 1. };
            weights[i] += w;
            for c in 0..3 {
                sums[i][c] += rgb[c] * w;
            }
        }
        let first = (0usize..24)
            .max_by(|a, b| weights[*a].total_cmp(&weights[*b]))
            .unwrap();
        if weights[first] < pixels.len() as f32 * 0.0005 {
            return Self {
                primary: [0.375, 0.38, 0.40],
                secondary: [0.16, 0.17, 0.21],
                third: None,
            };
        }
        let primary = tone(sums[first].map(|c| c / weights[first]));
        let second = (0usize..24)
            .filter(|i| {
                let d = i.abs_diff(first);
                d.min(24 - d) >= 3 && weights[*i] >= weights[first] * 0.12
            })
            .max_by(|a, b| weights[*a].total_cmp(&weights[*b]));
        let secondary = second
            .map(|i| tone(sums[i].map(|c| c / weights[i])))
            .unwrap_or_else(|| primary.map(|c| c * 0.48));
        let apart = |a: usize, b: usize| { let d = a.abs_diff(b); d.min(24 - d) };
        let third = second.and_then(|s| (0usize..24).filter(|&i| apart(i, first) >= 3 && apart(i, s) >= 3 && weights[i] >= weights[first] * 0.06).max_by(|a, b| weights[*a].total_cmp(&weights[*b]))).map(|i| tone(sums[i].map(|c| c / weights[i])));
        Self { primary, secondary, third }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cover_color_survives_black_letterboxing() {
        let mut im = image::RgbImage::from_pixel(64, 64, image::Rgb([0, 0, 0]));
        for y in 20..44 {
            for x in 0..64 {
                im.put_pixel(x, y, image::Rgb([220, 20, 45]));
            }
        }
        let p = Palette::from_image(&image::DynamicImage::ImageRgb8(im));
        assert!(p.primary[0] > p.primary[2] * 3.);
    }
    #[test]
    fn distinct_covers_produce_distinct_ambient_colors() {
        let p = |rgb| {
            Palette::from_image(&image::DynamicImage::ImageRgb8(
                image::RgbImage::from_pixel(8, 8, image::Rgb(rgb)),
            ))
        };
        let blue = p([25, 80, 220]);
        let green = p([20, 200, 70]);
        assert!(blue.primary[2] > blue.primary[1]);
        assert!(green.primary[1] > green.primary[2] * 2.);
        assert_ne!(blue, green);
    }
    #[test]
    fn a_third_colour_is_unlike_the_others() {
        let im = image::RgbImage::from_fn(60, 60, |x, _| image::Rgb(match x { 0..30 => [220, 30, 30], 30..48 => [30, 60, 220], _ => [40, 200, 60] }));
        let p = Palette::from_image(&image::DynamicImage::ImageRgb8(im));
        assert!(p.primary[0] > 0.5 && p.secondary[2] > 0.5 && p.third.is_some_and(|t| t[1] > t[0] * 2. && t[1] > t[2] * 2.), "{p:?}");
    }
    #[test]
    fn monochrome_art_stays_neutral() {
        let p = Palette::from_image(&image::DynamicImage::ImageRgb8(
            image::RgbImage::from_pixel(8, 8, image::Rgb([230, 230, 230])),
        ));
        assert!((p.primary[0] - p.primary[2]).abs() < 0.1);
    }
}
