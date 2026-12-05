//! Color themes, the album "lava lamp" background, font moods and karaoke styles.

use eframe::egui::{
    self, epaint::Mesh, epaint::Vertex, pos2, Color32, ColorImage, FontFamily, Painter, Rect,
    Shape, TextureHandle, TextureOptions,
};
use serde::{Deserialize, Serialize};

use crate::art::{from_hsv, to_hsv};
use crate::draw;

// ---------------------------------------------------------------- themes

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ThemeId {
    Karalume,
    Album,
    Aurora,
    Midnight,
    Mono,
    Paper,
    Rose,
    Ocean,
    Forest,
    Sunset,
}

impl ThemeId {
    pub const ALL: [ThemeId; 10] = [
        ThemeId::Karalume,
        ThemeId::Album,
        ThemeId::Aurora,
        ThemeId::Midnight,
        ThemeId::Mono,
        ThemeId::Paper,
        ThemeId::Rose,
        ThemeId::Ocean,
        ThemeId::Forest,
        ThemeId::Sunset,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ThemeId::Karalume => "Karalume",
            ThemeId::Album => "Album",
            ThemeId::Aurora => "Aurora",
            ThemeId::Midnight => "Midnight",
            ThemeId::Mono => "Mono",
            ThemeId::Paper => "Paper",
            ThemeId::Rose => "Rose",
            ThemeId::Ocean => "Ocean",
            ThemeId::Forest => "Forest",
            ThemeId::Sunset => "Sunset",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

const fn hex(c: u32) -> [f32; 3] {
    [
        ((c >> 16) & 0xff) as f32 / 255.0,
        ((c >> 8) & 0xff) as f32 / 255.0,
        (c & 0xff) as f32 / 255.0,
    ]
}

/// Everything the renderer needs to know about colors. Interpolated every
/// frame so switching themes or tracks blends smoothly.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub bg_top: [f32; 3],
    pub bg_bottom: [f32; 3],
    pub fg: [f32; 3],
    pub accent: [f32; 3],
    pub accent2: [f32; 3],
    /// 1 for light themes (dark text, light shadows).
    pub light: f32,
    /// Strength of the soft aurora glows.
    pub glow: f32,
    /// Strength of the lava lamp layer.
    pub lava: f32,
    pub blobs: [[f32; 3]; 4],
}

impl Look {
    pub fn approach(&mut self, t: &Look, k: f32) {
        let m = |a: &mut [f32; 3], b: [f32; 3]| *a = draw::mix(*a, b, k);
        m(&mut self.bg_top, t.bg_top);
        m(&mut self.bg_bottom, t.bg_bottom);
        m(&mut self.fg, t.fg);
        m(&mut self.accent, t.accent);
        m(&mut self.accent2, t.accent2);
        for i in 0..4 {
            m(&mut self.blobs[i], t.blobs[i]);
        }
        self.light += (t.light - self.light) * k;
        self.glow += (t.glow - self.glow) * k;
        self.lava += (t.lava - self.lava) * k;
    }

    pub fn is_light(&self) -> bool {
        self.light > 0.5
    }

    /// Text/icon color at a given opacity.
    pub fn ink(&self, a: f32) -> Color32 {
        draw::rgb(self.fg, a)
    }

    pub fn shadow_color(&self) -> [f32; 3] {
        if self.is_light() { [1.0; 3] } else { [0.0; 3] }
    }
}

fn flat(top: u32, bottom: u32, fg: u32, accent: u32, accent2: u32, light: bool) -> Look {
    let a = hex(accent);
    Look {
        bg_top: hex(top),
        bg_bottom: hex(bottom),
        fg: hex(fg),
        accent: a,
        accent2: hex(accent2),
        light: if light { 1.0 } else { 0.0 },
        glow: 0.0,
        lava: 0.0,
        blobs: [a, hex(accent2), a, hex(accent2)],
    }
}

pub fn hue_color(key: &str) -> [f32; 3] {
    use std::hash::{Hash, Hasher};
    let hue = if key.is_empty() {
        0.74
    } else {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        (h.finish() % 360) as f32 / 360.0
    };
    from_hsv(hue, 0.6, 0.95)
}

pub struct AlbumColors {
    pub palette: Vec<[f32; 3]>,
    pub accent: [f32; 3],
    pub accent2: [f32; 3],
}

/// The look a theme wants right now.
pub fn target(theme: ThemeId, track_key: &str, album: Option<&AlbumColors>) -> Look {
    match theme {
        ThemeId::Aurora => aurora(track_key),
        ThemeId::Album => match album {
            Some(a) => album_look(a),
            None => {
                // No cover yet: a lava lamp in the track's hue family.
                let mut l = aurora(track_key);
                let (h, s, _) = to_hsv(l.accent);
                l.blobs = [
                    from_hsv(h, s * 0.9, 0.6),
                    from_hsv(h + 0.08, s, 0.5),
                    from_hsv(h - 0.07, s * 0.8, 0.55),
                    from_hsv(h + 0.5, s * 0.5, 0.35),
                ];
                l.glow = 0.0;
                l.lava = 1.0;
                l
            }
        },
        ThemeId::Karalume => flat(0x2E1D15, 0x140D0B, 0xF4EBDD, 0xE0483B, 0x8F7465, false),
        ThemeId::Midnight => flat(0x161821, 0x0A0B0F, 0xF3F4F8, 0x8AB4FF, 0xC4A7FF, false),
        ThemeId::Mono => flat(0x1E1E1E, 0x111111, 0xFAFAFA, 0xFFFFFF, 0x9A9A9A, false),
        ThemeId::Paper => flat(0xF7F4EC, 0xEAE4D8, 0x1E1C19, 0xE4572E, 0x2E86AB, true),
        ThemeId::Rose => flat(0x2C161B, 0x140A0D, 0xFFEFF2, 0xFF7A93, 0xFFC2A8, false),
        ThemeId::Ocean => flat(0x0C2334, 0x06111C, 0xE8F6FF, 0x4FC3F7, 0x7CF2D4, false),
        ThemeId::Forest => flat(0x15251D, 0x0A120E, 0xEEF7F0, 0x7ED69A, 0xE3D27A, false),
        ThemeId::Sunset => flat(0x2F1B13, 0x140C09, 0xFFF3E8, 0xFF9F4A, 0xFF5E7E, false),
    }
}

fn aurora(track_key: &str) -> Look {
    let accent = hue_color(track_key);
    let (h, s, v) = to_hsv(accent);
    let accent2 = from_hsv(h + 0.12, s, v);
    Look {
        bg_top: draw::mix(accent, [0.0; 3], 0.7),
        bg_bottom: hex(0x09090D),
        fg: [1.0; 3],
        accent,
        accent2,
        light: 0.0,
        glow: 1.0,
        lava: 0.0,
        blobs: [accent, accent2, accent, accent2],
    }
}

fn album_look(a: &AlbumColors) -> Look {
    let pick = |i: usize| a.palette.get(i % a.palette.len().max(1)).copied().unwrap_or(a.accent);
    // Keep blobs mid-bright and saturated: colorful, but white text stays readable.
    let tame = |c: [f32; 3]| {
        let (h, s, v) = to_hsv(c);
        // Pale colors (cream, grey) get extra saturation-free darkening.
        let v_max = 0.42 + 0.2 * s.min(1.0);
        from_hsv(h, (s * 1.15).min(0.85), v.clamp(0.22, v_max))
    };
    let blobs = [tame(pick(0)), tame(a.accent), tame(pick(1)), tame(pick(2))];
    let (h0, s0, _) = to_hsv(pick(0));
    Look {
        bg_top: from_hsv(h0, s0 * 0.7, 0.16),
        bg_bottom: from_hsv(h0, s0 * 0.6, 0.06),
        fg: [1.0; 3],
        accent: a.accent,
        accent2: a.accent2,
        light: 0.0,
        glow: 0.0,
        lava: 1.0,
        blobs,
    }
}

// ---------------------------------------------------------------- background

/// Paints the themed background (gradient, glows and lava) into a rounded rect.
pub fn paint_background(
    painter: &Painter,
    rect: Rect,
    radius: f32,
    look: &Look,
    lava: Option<&TextureHandle>,
    opacity: f32,
) {
    let (w, h) = (rect.width(), rect.height());
    let glow_a = rect.left_top() + egui::vec2(w * 0.12, h * 0.06);
    let glow_b = rect.right_bottom() - egui::vec2(w * 0.08, h * 0.3);
    let m = w.max(h);
    draw::fill_rounded(painter, rect, radius, |p| {
        let t = ((p.y - rect.top()) / h).clamp(0.0, 1.0);
        let mut c = draw::mix(look.bg_top, look.bg_bottom, t.powf(0.75));
        if look.glow > 0.01 {
            let d1 = (p - glow_a).length() / m;
            let d2 = (p - glow_b).length() / m;
            let g = (-d1 * d1 * 2.6).exp() * 0.32 + (-d2 * d2 * 4.0).exp() * 0.14;
            c = draw::mix(c, look.accent, g * look.glow);
        }
        draw::rgb(c, opacity)
    });
    if let Some(tex) = lava {
        let a = (look.lava * opacity).clamp(0.0, 1.0);
        if a > 0.01 {
            textured_rounded(painter, rect, radius, tex.id(), Color32::from_white_alpha((a * 255.0) as u8));
        }
    }
}

/// Draws a texture stretched over a rounded rect (used for lava and cover art).
pub fn textured_rounded(painter: &Painter, rect: Rect, radius: f32, tex: egui::TextureId, tint: Color32) {
    let path = draw::rounded_path(rect, radius);
    let mut mesh = Mesh::with_texture(tex);
    let uv = |p: egui::Pos2| pos2((p.x - rect.left()) / rect.width(), (p.y - rect.top()) / rect.height());
    let c = rect.center();
    mesh.vertices.push(Vertex { pos: c, uv: uv(c), color: tint });
    for p in &path {
        mesh.vertices.push(Vertex { pos: *p, uv: uv(*p), color: tint });
    }
    let n = path.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(Shape::mesh(mesh));
}

/// A slow metaball "lava lamp" rendered into a small texture; the GPU's
/// bilinear upscale gives it soft, blurry edges for free. It moves slowly,
/// so it's redrawn at most 30 times a second, however fast the screen is.
#[derive(Default)]
pub struct Lava {
    tex: Option<TextureHandle>,
    /// When the texture was drawn, and at what size.
    made: Option<(f64, [usize; 2])>,
}

const LAVA_EVERY: f64 = 1.0 / 30.0;

// (x speed, y speed, x phase, y phase, radius)
const BLOBS: [(f32, f32, f32, f32, f32); 6] = [
    (0.23, 0.17, 0.0, 1.3, 0.33),
    (0.17, 0.29, 2.1, 0.2, 0.28),
    (0.31, 0.13, 4.0, 2.9, 0.24),
    (0.13, 0.23, 1.2, 4.4, 0.30),
    (0.27, 0.19, 5.3, 3.6, 0.22),
    (0.11, 0.31, 3.3, 5.5, 0.26),
];

impl Lava {
    pub fn render(&mut self, ctx: &egui::Context, size: egui::Vec2, look: &Look, time: f64) -> &TextureHandle {
        let w = ((size.x / 6.0) as usize).clamp(16, 160);
        let h = ((size.y / 6.0) as usize).clamp(12, 160);
        if let (Some(_), Some((at, dims))) = (&self.tex, self.made)
            && dims == [w, h]
            && (0.0..LAVA_EVERY).contains(&(time - at))
        {
            return self.tex.as_ref().expect("lava texture");
        }
        self.made = Some((time, [w, h]));
        let t = time as f32 * 0.9;
        // Area-based so blobs stay lava-sized in the short, wide widget too.
        let unit = ((w * h) as f32).sqrt() * 0.8;

        let centers: Vec<(f32, f32, f32, [f32; 3])> = BLOBS
            .iter()
            .enumerate()
            .map(|(i, (fx, fy, px, py, r))| {
                let cx = (0.5 + 0.46 * (t * fx + px).sin()) * w as f32;
                // Blobs rise and sink like wax, with a little sideways drift.
                let cy = (0.5 + 0.5 * (t * fy + py).sin() + 0.08 * (t * fx * 2.3 + py).sin()) * h as f32;
                let breathe = 1.0 + 0.12 * (t * 0.7 + i as f32).sin();
                (cx, cy, r * unit * breathe, look.blobs[i % 4])
            })
            .collect();

        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            let v = y as f32 / (h - 1).max(1) as f32;
            let base = draw::mix(look.bg_top, look.bg_bottom, v);
            for x in 0..w {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut field = 0.0;
                let mut col = [0.0f32; 3];
                let mut wsum = 0.0;
                for (cx, cy, r, c) in &centers {
                    let d2 = (fx - cx).powi(2) + (fy - cy).powi(2);
                    let g = r * r / (d2 + 1.0);
                    field += g;
                    let wt = g * g;
                    wsum += wt;
                    for k in 0..3 {
                        col[k] += c[k] * wt;
                    }
                }
                let col = if wsum > 0.0 { [col[0] / wsum, col[1] / wsum, col[2] / wsum] } else { base };
                let body = smoothstep(0.85, 1.5, field);
                let halo = smoothstep(0.25, 0.9, field) * 0.35;
                let mut c = draw::mix(base, col, (body * 0.9 + halo).min(1.0));
                // Gentle vignette toward the bottom so controls stay readable.
                let shade = 0.9 - 0.25 * v * v;
                for k in &mut c {
                    *k *= shade;
                }
                pixels.push(draw::rgb(c, 1.0));
            }
        }
        let image = ColorImage::new([w, h], pixels);
        match &mut self.tex {
            Some(tex) => tex.set(image, TextureOptions::LINEAR),
            None => self.tex = Some(ctx.load_texture("lava", image, TextureOptions::LINEAR)),
        }
        self.tex.as_ref().expect("lava texture")
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------- font moods

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FontMood {
    Auto,
    Clean,
    Calm,
    Aggressive,
    Chill,
    Electric,
    /// Pixel lettering for the 8-bit scene (not offered in the menu).
    Pixel,
}

impl FontMood {
    pub const ALL: [FontMood; 6] = [
        FontMood::Auto,
        FontMood::Clean,
        FontMood::Calm,
        FontMood::Aggressive,
        FontMood::Chill,
        FontMood::Electric,
    ];

    pub fn name(self) -> &'static str {
        match self {
            FontMood::Auto => "Auto",
            FontMood::Clean => "Clean",
            FontMood::Calm => "Calm",
            FontMood::Aggressive => "Aggressive",
            FontMood::Chill => "Chill",
            FontMood::Electric => "Electric",
            FontMood::Pixel => "Pixel",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// Resolves `Auto` using the track's genre.
    pub fn resolve(self, genre: Option<&str>) -> FontMood {
        match self {
            FontMood::Auto => genre.map(mood_for_genre).unwrap_or(FontMood::Clean),
            m => m,
        }
    }

    pub fn family(self) -> FontFamily {
        let name = match self {
            FontMood::Auto | FontMood::Clean => "mood-clean",
            FontMood::Calm => "mood-calm",
            FontMood::Aggressive => "mood-aggressive",
            FontMood::Chill => "mood-chill",
            FontMood::Electric => "mood-electric",
            FontMood::Pixel => "mood-pixel",
        };
        FontFamily::Name(name.into())
    }

    /// Optical size correction so every mood looks about the same size.
    pub fn scale(self) -> f32 {
        match self {
            FontMood::Aggressive => 1.06,
            FontMood::Chill => 1.12,
            FontMood::Electric => 0.94,
            FontMood::Pixel => 1.08,
            _ => 1.0,
        }
    }

    pub fn spacing(self) -> f32 {
        match self {
            FontMood::Aggressive => 0.6,
            FontMood::Electric => 1.0,
            FontMood::Pixel => 0.5,
            _ => 0.0,
        }
    }

    pub fn transform(self, s: &str) -> String {
        match self {
            FontMood::Aggressive => s.to_uppercase(),
            FontMood::Chill => s.to_lowercase(),
            _ => s.to_string(),
        }
    }
}

pub fn mood_for_genre(genre: &str) -> FontMood {
    let g = genre.to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| g.contains(k));
    if has(&["metal", "punk", "hard rock", "hardcore", "rap", "hip-hop", "hip hop", "trap", "drill", "grunge", "industrial", "rock"]) {
        FontMood::Aggressive
    } else if has(&["electronic", "dance", "house", "techno", "edm", "trance", "dubstep", "k-pop", "j-pop", "reggaeton", "urbano", "disco", "synth"]) {
        FontMood::Electric
    } else if has(&["r&b", "soul", "reggae", "lo-fi", "lofi", "chill", "indie", "alternative", "funk", "bossa", "latin"]) {
        FontMood::Chill
    } else if has(&["classical", "jazz", "folk", "acoustic", "singer", "ambient", "new age", "soundtrack", "easy listening", "blues", "country", "gospel", "christian", "vocal", "opera", "piano"]) {
        FontMood::Calm
    } else {
        FontMood::Clean
    }
}

// ---------------------------------------------------------------- karaoke styles

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum KStyle {
    Off,
    Sweep,
    Bounce,
    Wave,
    Neon,
}

impl KStyle {
    pub const ALL: [KStyle; 5] = [KStyle::Off, KStyle::Sweep, KStyle::Bounce, KStyle::Wave, KStyle::Neon];

    pub fn name(self) -> &'static str {
        match self {
            KStyle::Off => "Off",
            KStyle::Sweep => "Sweep",
            KStyle::Bounce => "Bounce",
            KStyle::Wave => "Wave",
            KStyle::Neon => "Neon",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}
