//! Karaoke renderers for the line being sung.
//!
//! - Sweep:  color fills the line left to right with a soft, accent-tinted edge.
//! - Bounce: words light up one by one; the current word hops and pops.
//! - Wave:   sung letters ripple in a wave of the theme's accent colors.
//! - Neon:   letters ignite into glowing neon tubes as they're sung.

use std::f32::consts::PI;
use std::sync::Arc;

use eframe::egui::{pos2, vec2, FontId, Galley, Painter, Pos2, Rect};

use crate::draw::{self, Text};
use crate::theme::{KStyle, Look};

pub struct Line<'a> {
    pub painter: &'a Painter,
    /// Paint origin of `galley` (its center x when `center`).
    pub pos: Pos2,
    /// The whole line laid out normally.
    pub galley: &'a Arc<Galley>,
    pub text: &'a str,
    pub font: FontId,
    pub spacing: f32,
    pub wrap: f32,
    pub center: bool,
    /// How far through the line the singer is, 0..1.
    pub progress: f32,
    pub alpha: f32,
    pub look: &'a Look,
    pub time: f32,
    pub shadow: bool,
    pub halo: bool,
}

pub fn draw(style: KStyle, l: &Line) {
    match style {
        KStyle::Off => whole(l),
        KStyle::Sweep => sweep(l),
        KStyle::Bounce => per_glyph(l, bounce),
        KStyle::Wave => per_glyph(l, wave),
        KStyle::Neon => per_glyph(l, neon),
    }
}

fn whole(l: &Line) {
    if l.shadow {
        draw::shadow(l.painter, l.pos, l.galley, l.alpha, l.look.shadow_color());
    }
    if l.halo {
        draw::glow(l.painter, l.pos, l.galley, draw::rgb(l.look.accent, 0.1 * l.alpha));
    }
    draw::paint(l.painter, l.pos, l.galley, l.look.ink(l.alpha));
}

fn sweep(l: &Line) {
    let (p, g, look) = (l.painter, l.galley, l.look);
    if l.shadow {
        draw::shadow(p, l.pos, g, l.alpha, look.shadow_color());
    }
    if l.halo {
        draw::glow(p, l.pos, g, draw::rgb(look.accent, 0.1 * l.alpha));
    }
    draw::paint(p, l.pos, g, look.ink(l.alpha * 0.45));

    let rows: Vec<Rect> = g.rows.iter().map(|r| r.rect().translate(l.pos.to_vec2())).collect();
    let total: f32 = rows.iter().map(|r| r.width()).sum();
    let mut left = total * l.progress.clamp(0.0, 1.0);
    const SOFT: f32 = 26.0;
    for r in rows {
        if left <= 0.0 {
            break;
        }
        let w = left.min(r.width());
        left -= w;
        let edge = r.left() + w;
        let clip = |x0: f32, x1: f32| Rect::from_min_max(pos2(x0, r.top() - 8.0), pos2(x1, r.bottom() + 8.0));
        let solid_end = if left > 0.0 { edge } else { edge - SOFT };
        if solid_end > r.left() {
            draw::paint(&p.with_clip_rect(clip(r.left() - 6.0, solid_end)), l.pos, g, look.ink(l.alpha));
        }
        if left <= 0.0 {
            // Soft leading edge that fades from full ink into the accent color.
            const SLICES: usize = 6;
            for i in 0..SLICES {
                let x0 = (edge - SOFT + SOFT * i as f32 / SLICES as f32).max(r.left() - 6.0);
                let x1 = edge - SOFT + SOFT * (i + 1) as f32 / SLICES as f32;
                if x1 <= x0 {
                    continue;
                }
                let t = (i as f32 + 0.5) / SLICES as f32;
                let col = draw::mix(look.fg, look.accent, t);
                let a = l.alpha * (1.0 - t * 0.55);
                draw::paint(&p.with_clip_rect(clip(x0, x1)), l.pos, g, draw::rgb(col, a));
            }
        }
    }
}

// ---------------------------------------------------------------- per-glyph styles

struct Glyph {
    galley: Arc<Galley>,
    text: String,
    /// Top-left of the glyph relative to the line origin.
    x: f32,
    y: f32,
    w: f32,
    /// Index among sung characters (spaces excluded).
    ci: usize,
    wi: usize,
}

struct Flow {
    glyphs: Vec<Glyph>,
    /// Character index range of each word.
    words: Vec<(usize, usize)>,
    count: usize,
    row_h: f32,
}

/// Lays out each character separately (so it can move on its own), wrapping
/// by word like the normal layout does.
fn flow(l: &Line) -> Flow {
    let layout = |s: &str, size: f32| Text::new(size, l.font.family.clone()).layout(l.painter, s.to_string());
    let space = layout(" ", l.font.size).size().x + l.spacing;
    let row_h = layout("Ág", l.font.size).size().y;

    let mut words: Vec<Vec<(String, Arc<Galley>)>> = Vec::new();
    for w in l.text.split_whitespace() {
        words.push(w.chars().map(|c| (c.to_string(), layout(&c.to_string(), l.font.size))).collect());
    }
    let width = |w: &Vec<(String, Arc<Galley>)>| -> f32 {
        w.iter().map(|(_, g)| g.size().x + l.spacing).sum::<f32>() - l.spacing
    };

    // Greedy word wrap.
    let mut rows: Vec<(Vec<usize>, f32)> = vec![(Vec::new(), 0.0)];
    for (i, w) in words.iter().enumerate() {
        let ww = width(w);
        let row = rows.last_mut().expect("row");
        let needed = if row.0.is_empty() { ww } else { row.1 + space + ww };
        if needed > l.wrap && !row.0.is_empty() {
            rows.push((vec![i], ww));
        } else {
            row.0.push(i);
            row.1 = needed;
        }
    }

    let mut glyphs = Vec::new();
    let mut ranges = vec![(0, 0); words.len()];
    let mut ci = 0;
    for (r, (idxs, rw)) in rows.iter().enumerate() {
        let mut x = if l.center { -rw / 2.0 } else { 0.0 };
        let y = r as f32 * row_h;
        for &wi in idxs {
            let start = ci;
            for (text, g) in &words[wi] {
                let w = g.size().x;
                glyphs.push(Glyph { galley: g.clone(), text: text.clone(), x, y, w, ci, wi });
                x += w + l.spacing;
                ci += 1;
            }
            ranges[wi] = (start, ci);
            x += space - l.spacing;
        }
    }
    Flow { glyphs, words: ranges, count: ci, row_h }
}

/// What one glyph should look like this frame.
struct Paint {
    offset: [f32; 2],
    scale: f32,
    color: [f32; 3],
    alpha: f32,
    glow: Option<([f32; 3], f32)>,
}

fn per_glyph(l: &Line, style: fn(&Line, &Flow, &Glyph, f32) -> Paint) {
    let f = flow(l);
    let cursor = l.progress.clamp(0.0, 1.0) * f.count as f32;
    let origin = l.pos.to_vec2();
    let shadow = l.look.shadow_color();
    for g in &f.glyphs {
        let p = style(l, &f, g, cursor);
        let mut galley = g.galley.clone();
        let mut pos = pos2(g.x, g.y) + origin + vec2(p.offset[0], p.offset[1]);
        if p.scale > 1.01 {
            // Re-layout bigger and keep the glyph centered on its slot.
            let size = (l.font.size * p.scale * 2.0).round() / 2.0;
            galley = Text::new(size, l.font.family.clone()).layout(l.painter, g.text.clone());
            pos += vec2((g.w - galley.size().x) / 2.0, (f.row_h - galley.size().y) / 2.0);
        }
        if l.shadow {
            draw::shadow(l.painter, pos, &galley, p.alpha, shadow);
        }
        if let Some((gc, ga)) = p.glow {
            for (dx, dy, k) in [
                (0.0, 0.0, 1.0), (2.5, 0.0, 0.8), (-2.5, 0.0, 0.8), (0.0, 2.5, 0.8), (0.0, -2.5, 0.8),
                (4.5, 2.0, 0.45), (-4.5, -2.0, 0.45), (-4.5, 2.0, 0.45), (4.5, -2.0, 0.45),
            ] {
                draw::paint(l.painter, pos + vec2(dx, dy), &galley, draw::rgb(gc, ga * k));
            }
        }
        draw::paint(l.painter, pos, &galley, draw::rgb(p.color, p.alpha));
    }
}

fn bounce(l: &Line, f: &Flow, g: &Glyph, cursor: f32) -> Paint {
    let (a, b) = f.words[g.wi];
    let wp = ((cursor - a as f32) / (b - a).max(1) as f32).clamp(0.0, 1.0);
    let active = cursor >= a as f32 && cursor < b as f32;
    // A quick hop at the start of each word, then it settles.
    let hop = if active { (PI * (wp * 2.2).min(1.0)).sin() } else { 0.0 };
    let (color, alpha) = if active {
        (draw::mix(l.look.fg, l.look.accent, 0.85), l.alpha)
    } else if cursor >= b as f32 {
        (l.look.fg, l.alpha)
    } else {
        (l.look.fg, l.alpha * 0.42)
    };
    // Letters within the active word ripple slightly one after another.
    let ripple = if active { (wp * PI * 2.0 - (g.ci - a) as f32 * 0.6).sin().max(0.0) * 0.25 } else { 0.0 };
    Paint {
        offset: [0.0, -l.font.size * 0.2 * (hop + ripple * hop)],
        scale: 1.0 + 0.14 * hop,
        color,
        alpha,
        glow: active.then_some((l.look.accent, 0.08 * l.alpha * hop)),
    }
}

fn wave(l: &Line, _f: &Flow, g: &Glyph, cursor: f32) -> Paint {
    let ci = g.ci as f32;
    let sung = (cursor - ci).clamp(0.0, 1.0);
    let near = (-(cursor - ci - 0.5).powi(2) * 0.9).exp();
    let ripple = (l.time * 4.2 - ci * 0.5).sin() * 0.5 + 0.5;
    let lift = l.font.size * (0.1 * ripple * sung + 0.22 * near);
    let hue_t = (l.time * 1.3 + ci * 0.28).sin() * 0.5 + 0.5;
    let sung_col = draw::mix(l.look.accent, l.look.accent2, hue_t);
    Paint {
        offset: [0.0, -lift],
        scale: 1.0 + 0.1 * near,
        color: draw::mix(l.look.fg, sung_col, sung),
        alpha: l.alpha * (0.45 + 0.55 * sung.max(near)),
        glow: None,
    }
}

fn neon(l: &Line, _f: &Flow, g: &Glyph, cursor: f32) -> Paint {
    let ci = g.ci as f32;
    let lit = (cursor - ci).clamp(0.0, 1.0);
    let pulse = 0.85 + 0.15 * (l.time * 5.0).sin();
    // The tube that's just switching on flickers.
    let flicker = if cursor >= ci && cursor < ci + 1.0 {
        0.55 + 0.45 * ((l.time * 37.0 + ci).sin() * (l.time * 23.0).cos()).abs()
    } else {
        1.0
    };
    let tube = draw::mix(l.look.accent, [1.0; 3], if l.look.is_light() { 0.0 } else { 0.35 });
    Paint {
        offset: [0.0, 0.0],
        scale: 1.0,
        color: draw::mix(l.look.fg, tube, lit),
        alpha: l.alpha * (0.35 + 0.65 * lit) * flicker,
        // Glow reads as a smudge on light backgrounds, so keep it subtle there.
        glow: (lit > 0.01).then_some((
            l.look.accent,
            0.24 * lit * pulse * flicker * l.alpha * if l.look.is_light() { 0.4 } else { 1.0 },
        )),
    }
}

// ---------------------------------------------------------------- song waveform

/// A SoundCloud-style outline of the song, `n` bars from 0 to 1. Karalume
/// doesn't hear the audio, so the shape comes from the lyrics: choruses
/// (lines sung more than once) are loud, verses in between, instrumental
/// stretches and the intro and outro quiet. A texture seeded by `seed`
/// gives every song its own look, the same each time.
pub fn song_wave(lines: &[crate::lyrics::LyricLine], dur_ms: f64, seed: u64, n: usize) -> Vec<f32> {
    let n = n.max(1);
    let norm = |s: &str| s.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect::<String>();
    let mut counts = std::collections::HashMap::<String, u32>::new();
    for l in lines {
        let k = norm(&l.text);
        if !k.is_empty() {
            *counts.entry(k).or_default() += 1;
        }
    }
    let has_lyrics = !counts.is_empty();
    let dur = dur_ms.max(1.0);

    let level = |t: f64| -> f32 {
        if !has_lyrics {
            // A generic song arc: rising, with a few swells.
            let u = (t / dur) as f32;
            let swell = (u * 7.0 * PI + (seed % 7) as f32).sin() * 0.5 + 0.5;
            return 0.45 + 0.25 * swell * (u * PI).sin().sqrt();
        }
        let Some(i) = lines.iter().rposition(|l| l.time_ms as f64 <= t) else { return 0.32 };
        let line = &lines[i];
        let key = norm(&line.text);
        let end = lines.get(i + 1).map_or(dur, |l| l.time_ms as f64);
        if key.is_empty() || t - line.time_ms as f64 > 9000.0 {
            return 0.34; // a break, or a long held note fading
        }
        let chorus = counts.get(&key).copied().unwrap_or(1) >= 2;
        let dense = (key.len() as f64 / ((end - line.time_ms as f64) / 1000.0).max(0.5) / 18.0).min(1.0) as f32;
        (if chorus { 0.86 } else { 0.6 }) + 0.1 * dense
    };

    // Section levels, smoothed so sections swell rather than jump.
    let raw: Vec<f32> = (0..n).map(|i| level((i as f64 + 0.5) / n as f64 * dur)).collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (i.saturating_sub(2), (i + 2).min(n - 1));
        let base = raw[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
        let u = (i as f32 + 0.5) / n as f32;
        let ends = (u / 0.03).min((1.0 - u) / 0.05).clamp(0.0, 1.0);
        let grain = noise(seed, i as u64);
        let beat = if i % 2 == 0 { 1.0 } else { 0.9 };
        out.push((base * (0.62 + 0.38 * grain) * beat * (0.35 + 0.65 * ends)).clamp(0.05, 1.0));
    }
    out
}

fn noise(seed: u64, i: u64) -> f32 {
    let mut x = seed ^ i.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    (x % 10_000) as f32 / 10_000.0
}

#[cfg(test)]
mod wave_tests {
    use super::*;
    use crate::lyrics::LyricLine;

    #[test]
    fn choruses_are_louder() {
        let l = |t: u64, s: &str| LyricLine { time_ms: t, text: s.into() };
        let lines = vec![
            l(10_000, "a verse that is sung once"),
            l(20_000, "the chorus line"),
            l(30_000, ""),
            l(50_000, "another verse line here"),
            l(60_000, "the chorus line"),
            l(70_000, ""),
        ];
        let w = song_wave(&lines, 100_000.0, 7, 100);
        let avg = |a: usize, b: usize| w[a..b].iter().sum::<f32>() / (b - a) as f32;
        assert!(avg(21, 29) > avg(11, 19), "chorus over verse");
        assert!(avg(11, 19) > avg(36, 48), "verse over the break");
        assert_eq!(w, song_wave(&lines, 100_000.0, 7, 100), "stable");
    }
}
