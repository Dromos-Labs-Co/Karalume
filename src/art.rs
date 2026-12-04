//! Album art decoding and palette extraction.

use eframe::egui::ColorImage;
use image::imageops::FilterType;

pub struct Art {
    /// Square, display-sized cover.
    pub image: ColorImage,
    /// Dominant colors, most prominent first (sRGB 0..1).
    pub palette: Vec<[f32; 3]>,
    /// The most vivid usable color, brightened for text and effects.
    pub accent: [f32; 3],
    /// A second vivid color, distinct from `accent` when possible.
    pub accent2: [f32; 3],
}

pub fn analyze(bytes: &[u8]) -> Option<Art> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return None;
    }
    // Video thumbnails are 16:9; use the centered square.
    let s = w.min(h);
    let square = image::imageops::crop_imm(&img, (w - s) / 2, (h - s) / 2, s, s).to_image();
    let display = image::imageops::resize(&square, 160, 160, FilterType::Triangle);
    let small = image::imageops::resize(&square, 40, 40, FilterType::Triangle);

    let px: Vec<[f32; 3]> = small
        .pixels()
        .map(|p| [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0])
        .collect();
    let clusters = kmeans(&px, 6);
    let total = px.len() as f32;

    // Prominence favours large, colorful, not-too-dark clusters.
    let mut ranked: Vec<([f32; 3], f32, f32)> = clusters
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(c, n)| {
            let (_, s, v) = to_hsv(*c);
            let share = *n as f32 / total;
            let score = share * (0.35 + s) * if v < 0.12 { 0.25 } else { 1.0 };
            (*c, score, share)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let palette: Vec<[f32; 3]> = ranked.iter().map(|r| r.0).collect();

    let vivid = |c: &[f32; 3]| {
        let (_, s, v) = to_hsv(*c);
        s * v.sqrt()
    };
    let mut by_vivid: Vec<&([f32; 3], f32, f32)> = ranked.iter().filter(|r| r.2 > 0.03).collect();
    by_vivid.sort_by(|a, b| vivid(&b.0).total_cmp(&vivid(&a.0)));
    let a1 = by_vivid.first().map(|r| r.0).unwrap_or([0.7, 0.6, 1.0]);
    let a2 = by_vivid
        .iter()
        .map(|r| r.0)
        .find(|c| hue_dist(to_hsv(*c).0, to_hsv(a1).0) > 0.08)
        .unwrap_or_else(|| shift_hue(a1, 0.08));

    Some(Art {
        image: ColorImage::from_rgba_unmultiplied([160, 160], display.as_raw()),
        palette,
        accent: brighten(a1),
        accent2: brighten(a2),
    })
}

fn kmeans(px: &[[f32; 3]], k: usize) -> Vec<([f32; 3], usize)> {
    // Seed with luminance quantiles so seeds are spread out.
    let mut sorted = px.to_vec();
    sorted.sort_by(|a, b| luma(*a).total_cmp(&luma(*b)));
    let mut centers: Vec<[f32; 3]> = (0..k).map(|i| sorted[(i * 2 + 1) * sorted.len() / (2 * k)]).collect();
    let mut counts = vec![0usize; k];
    for _ in 0..10 {
        let mut sums = vec![[0.0f32; 3]; k];
        counts.iter_mut().for_each(|c| *c = 0);
        for p in px {
            let i = (0..k)
                .min_by(|&a, &b| dist2(*p, centers[a]).total_cmp(&dist2(*p, centers[b])))
                .unwrap_or(0);
            counts[i] += 1;
            for j in 0..3 {
                sums[i][j] += p[j];
            }
        }
        for i in 0..k {
            if counts[i] > 0 {
                let n = counts[i] as f32;
                centers[i] = [sums[i][0] / n, sums[i][1] / n, sums[i][2] / n];
            }
        }
    }
    centers.into_iter().zip(counts).collect()
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn hue_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(1.0 - d)
}

pub fn to_hsv(c: [f32; 3]) -> (f32, f32, f32) {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if max == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.0) / 6.0
    } else if max == c[1] {
        ((c[2] - c[0]) / d + 2.0) / 6.0
    } else {
        ((c[0] - c[1]) / d + 4.0) / 6.0
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

pub fn from_hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = h.rem_euclid(1.0) * 6.0;
    let c = v * s;
    let x = c * (1.0 - (h6 % 2.0 - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

/// Lifts a color so it reads well as text/effects on a dark background.
pub fn brighten(c: [f32; 3]) -> [f32; 3] {
    let (h, s, v) = to_hsv(c);
    from_hsv(h, s.clamp(0.0, 0.8), v.max(0.88))
}

fn shift_hue(c: [f32; 3], by: f32) -> [f32; 3] {
    let (h, s, v) = to_hsv(c);
    from_hsv(h + by, s, v)
}
